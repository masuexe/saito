# GP Program Deck editor

Desktop Canary builds (`SAITO_CANARY=1`) include **EXEGP** in the main menu game selector. Switch to **EXEGP** and choose **Edit** (编辑) to open the deck editor. With only a GP image configured, Saito starts on EXEGP. With no games configured, select EXEGP on the resource setup screen first. The editor uses Simplified Chinese. Select an original 8 MiB Japanese Battle Chip GP (`A89J`) or US Battle Chip Challenge (`A89E`) image when prompted. Saito verifies the header and SHA-256 digest independently of the filename. Both versions share the same `.gp.toml` format. The Rust preview follows measured Japanese rules. US SRAM compatibility is unverified. Saito remembers it in the existing extra GBA settings. You can edit decks without a playable game installed. GP stays outside the playable game list and SRAM is read-only.

To try the [desktop integration](../../docs/exegp-editor-integration.md) in a development build, run this from the workspace root.

```sh
SAITO_ENABLE_GP_EDITOR=1 cargo run --locked -p saito --bin saito
```

The window starts with an unnamed draft. Use 保存构筑 to pick its first filename. Relative names in an unnamed draft start in your home directory. Saving selects the new file for subsequent edits. Exporting a copy leaves the draft unnamed.

## Standalone example

The standalone window uses the same editor and runs independently of your Saito profile.

From the workspace root, set `SAITO_EXEGP_ROM` to the path of an 8 MiB Japanese or US dump. Choose a filename ending in `.gp.toml`. If it already exists, the editor opens it.

```sh
export SAITO_EXEGP_ROM=/path/to/exegp.gba
cargo run --locked -p exegp-compat --example deck -- practice.gp.toml
```

To start from a 32 KiB SRAM copy, give a **new** draft filename, the save path, and the file number (1 or 2, default 1). The command line imports the equipped deck. The window can also read any of the three decks in either file. It checks the block header and byte sum and tries the mirror if the first block fails those checks.

```sh
cargo run --locked -p exegp-compat --example deck -- imported.gp.toml /path/to/copy.sav 1
```

Select a socket and click a library entry. Selecting NAVI switches the library to operators. Click a sort key again to reverse it. An empty program socket is legal. Filling a socket selects the next empty position in the same group. Clearing chips preserves the Navi and upgrade levels. Use 保存构筑 to save, then reopen the draft with the first command.

Use the element buttons to narrow the list. 仅看可装 keeps entries that fit the selected socket and the current capacity. Hover over a candidate to compare its HP, AP, SP and MB with the equipped entry and see the projected budget. The comparison uses the raw cartridge values.

To rearrange chips, select an occupied socket, click 移动 / 互换 and choose a destination. Hover over a target to preview the resulting capacity. An occupied target exchanges the two chips. An empty target receives the chip. Click the source again to cancel. Each move or exchange is a single edit for 撤销 (undo) and 重做 (redo).

## Managing decks

Open 卡组管理 to see the drafts and SRAM files beside the current draft. Select a file, paste a path, or choose 浏览 to use the system file picker. Relative paths start at the current draft's directory. New names without an extension receive the suffix `.gp.toml`.

| Action | Result |
| --- | --- |
| 打开构筑 | Open another draft. Save first or explicitly discard pending edits. |
| 新建构筑 | Start a blank deck with a new filename. 保存构筑 writes the file. |
| 导入卡组 | Bring the deck and capacity settings from a draft or a read-only `.sav` into the current document. For SRAM choose file 1 or 2 and either 已装备 or a numbered deck. Undo restores the previous deck. |
| 导出副本 | Write the current state to a new draft. This preserves the active filename, undo history and unsaved changes. Existing files are refused. |

## Scope

- The list and sockets show 16×16 icons. The detail panel shows the 64×56 illustration. The editor reads both from the selected image in memory using the [Trill BCC graphics layout](https://github.com/HCTOrganization/trill/blob/caa9b37f0be69906196f66f7e234eb6798030ee5/trill-gamesupport-bcc-dataview/src/rom.rs). Invalid graphics offsets leave the corresponding preview empty. Drafts contain no graphics.
- The board and library display Simplified Chinese names. Hover over a candidate to preview its original name, hit rating and effect. Navi previews also show evasion and the special attack. Search accepts space-separated combinations of Chinese names, original names, Chinese attack names, effect descriptions and numeric IDs. The draft stores only the twelve numeric IDs, the capacity bonus, and the per-slot budget. This experimental format is separate from playable `.saitotactic` files.
- New drafts use the research sample's +160 MB and 80 MB per R/L slot. Imported drafts keep their own values. The picker checks chip class, total wired capacity and separate R/L ceilings. It does not enforce inventory counts or PvP rules.
- [A89J notes](https://github.com/masuexe/rockmanexe-reverse/tree/a0f6da9/docs/exegp) document the chip tables and the reproducible 270/330 MB sample. The [Trill BCC editor](https://github.com/HCTOrganization/trill/tree/caa9b37f0be69906196f66f7e234eb6798030ee5/trill-gamesupport-bcc-ui) and its [data model](https://github.com/HCTOrganization/trill/tree/caa9b37f0be69906196f66f7e234eb6798030ee5/trill-gamesupport-bcc-dataview) informed the slot layout, ID ranges, save format and field interpretations. The selection experiment uses the wiring and SP to preview the measured route.

## Chinese text

The GP Simplified Chinese translation project provided these editor strings with the author's permission. The table in `locales/zh-Hans.toml` contains the 190 selectable chips and 49 Navis. It uses the supplied Chinese names and compact descriptions, expands version marks for display and preserves two short attack labels as search aliases. Ratings are descriptive text only. The original Japanese or English names and numeric parameters come from the selected ROM.

To refresh the table, run this from the workspace root with the translation project's source archive. Remove `--check` to write the file. The importer reads JSON data only. No patcher, ROM, font, story script or source archive is required in the repository.

```sh
python3 crates/exegp-compat/tools/import_zh_hans.py /path/to/source.zip --check
```

## Desktop battle inspector

Choose **战斗调试** in the deck editor. Manual mode and each reference sample keep separate histories and in-memory checkpoints. The selection experiment has independent inputs and an undoable trial. **上一步** replays the retained inputs from the initial state. **重置** clears the current history while keeping the checkpoint. **记录快照** captures the current turn, clock, HP, slot state and log. **恢复快照** restores that exact branch. Closing the window or reopening the inspector with a different deck discards the session. Loading a new opponent starts a fresh manual session.

- **手动结算** uses the current draft and a mirrored opponent. At step zero, **载入对手** opens a second validated `.gp.toml` read-only. Each side starts at 500 HP for testing. Click either side's slot to supply a successful action. Dimmed chips lack a verified formula. **下一回合** explicitly changes the turn. The step counter in this mode is independent of emulator time.
- **样本回放** opens the reference samples independently of the draft. Use **播放** to play the 17 HP changes and two turn boundaries, **暂停** to pause and **重播** to restart after the last step. The speed button cycles through 1×, 2×, 4× and 0.5×. At 1× each event lasts 1.2 seconds regardless of frame spacing. Stepping, taking or restoring a checkpoint and switching modes pause playback. A calculated HP mismatch stops playback before the divergent action.
- **原始卡组** (R6-S01) and **交换 02 / 04** (R4-B01) switch samples at the same step. Click a turn to seek to its start or click and drag the timeline to inspect any step. Switching or seeking pauses playback. **跳到差异** goes to the yellow marker at the first different HP reading. At step 18, frame 9068, the opponent has 60 HP in the original and 90 HP after swapping slots 2 and 4. Both reach zero at frame 9585. This comparison uses the two measured schedules only.
- **选槽实验** previews the current draft against a mirror or a separately loaded opponent. Enter one to four hexadecimal digits with an optional `0x` prefix and press Enter or **应用**. The ±1 buttons change the typed value with 16-bit wraparound. T1–T3 recall measured pre-selection states. An invalid value leaves the applied paths intact. Both decks use physical slot numbers, including empty positions. **先手预测** compares the three pairs using projected HP, SP, elements and action words. **选槽明细** lists the six positions with catalog HP, AP and SP. These two views show the initial selections.
- **逐步推演** covers the three pairs and an optional field settlement. **固定样本** starts both sides at 500 HP with neutral Navis. The **构筑场地** buttons (0–6) use HP, element and defense from each deck’s Navi. Switching conditions resets the trial. Choose **按预测** to apply the previewed outcome, including chip damage. To override it without changing chip HP, confirm a verified hit with **按命中结算**, confirm no HP change with **HP 不变**, or use **录入 HP** to enter both remaining HP values. A later tie prompts for its live word only when earlier draws could not be predicted. **回退** undoes one confirmation or word. Changing the opponent or selection state starts a fresh trial. Switching tabs preserves progress.
- The inspector opens with the deck diagram. Colored links mark each selected path. A solid highlight identifies the current source and dots mark earlier actions in the turn. **看数据表** switches to the detailed stats, where a vertical bar marks selections and an outline marks the current source. Empty opponent records retain their numbers and HP values are initial catalog values. Record #21 is an opponent R Slot-In outside the turn-two path.

Per-slot counts include only actions attributed to a specific position. The manual settlement mode requires explicit HP inputs for chip damage. Debugging never writes to the draft or SRAM.

## Checking battle HP changes

The [battle module](src/battle.rs) settles a successful action supplied by the caller. Give it the starting HP ceilings, available decks, frame, actor and either a deck position or a catalog chip ID. It returns an event with both HP pairs. The caller remains responsible for hit chance, scheduling and R/L triggers.

[`slot_paths`](src/battle/selection.rs) derives both paths from the 16-bit word at 0x020070F8 immediately before an automatic selection frame. [Frame checks](https://github.com/masuexe/rockmanexe-reverse/blob/9141fee/docs/exegp/notes/round6-selection-rule.md#7-frame-checks) cover frames 2266 (absolute), 3825 and 8780 (relative to the post-warm-up snapshot). `Selection::from_state` maps the second path to opponent records for the replay samples. The samples supply a fresh measured word for each turn. The [battle preview](../saito-gp-battle/README.md) computes successive words for the three measured round 13 openings.

[`initiative::compare`](src/battle/initiative.rs) checks live HP and SP, then element advantage, then speed. Equal speeds without an element advantage require the word immediately before the attempt. The inspector uses the word after eight draws for the first pair on the measured route. Later ties use the word projected through the preceding attempts. Missing words show **待判定**. Presets change only the selection state. They do not apply damage or restore the battle from a replay.

[`turn::Turn`](src/battle/turn.rs) combines path selection, initiative and HP settlement for two physical decks. Call `status()` before each step. Use `supply_word` only at `NeedsWord` and `settle` only at `Ready`. Both confirmed hits and observed HP spend the attempted slot. Invalid inputs preserve HP and the pending actor. Callers can supply intermediate chip HP with `observe_chip`. The desktop trial only accepts manual HP observations for Navis. Timing, root actions, charge shots, R/L and later turns are outside the trial. Run `cargo test -p exegp-compat --test turn` for synthetic fixtures including the first five confirmed HP changes of the baseline.

[Round 9](https://github.com/masuexe/rockmanexe-reverse/blob/26da8b1/docs/exegp/notes/round9-action-effects.md) covers the stage-zero route with defending stats 89/75 and 500 HP ceilings. `Turn::predict()` returns the next turn snapshot, attempt, draw count and impact for the measured versions of chips 4, 30, 31, 68 and 119. Keep the original snapshot to undo. A miss leaves both HP pairs unchanged. A hit by 30 or 31 samples all three opposing positions, including spent, destroyed and empty slots. A hit on an empty position still deals 90 Navi damage. The estimate stops before KO, unsupported effects and missing live words.

[Controlled neutral attacks](https://github.com/masuexe/rockmanexe-reverse/blob/7b5aebb/docs/exegp/notes/neutral-programs.md) extend prediction to catalog IDs 1–7, 16–19 and 23–25. Cannons hit the Navi alone. Rear attacks additionally hit the last living program on the chosen path when one exists. Bombs hit all surviving selected programs, even after they acted. Swords draw one path position after a successful hit. Holes block 23–25 before accuracy. Predictions check the ID, AP, accuracy and complete effect word.

[Elemental programs and Barrier](https://github.com/masuexe/rockmanexe-reverse/blob/41d5f0b/docs/exegp/notes/elemental-programs.md) bring the deck trial to 71 catalog IDs across fields 0–6, including the seven setters below. Other programs may still resolve when blocked on holes.

| Program IDs | Verified outcome |
|---|---|
| 1–3, 40–42, 48 | Navi only |
| 4–15, 55–57, 66–68 | Navi and last living selected program |
| 16–22, 43–45, 98–100 | Navi and all living selected programs |
| 23–32 | Navi and one random selected position. Only 32 crosses holes |
| 51–54, 75–77 | One accuracy check for two to four hits |
| 117–124 | Recover AP up to the acting Navi's maximum HP |
| 145 | Absorb the next successful attack, including all its hits, before a target draw |
| 184–190 | Change the field |

Fire gains a bonus on grass. Fire clears grass, water clears lava and wood changes aluminum to grass, even on a miss or an absorbed attack. Evaluate damage on the original field. Barrier activation does not stack. Misses, hole blocks, field changes and recovery preserve the barrier. A manual HP observation alone cannot distinguish a miss from absorption. Use **按预测** to preserve that distinction.

In fixed-sample mode `Turn::forecast` uses these predictions on a copy until a manual step is needed. From there it projects only the [R8 draw counts](https://github.com/masuexe/rockmanexe-reverse/blob/1485809/docs/exegp/notes/round8-chip68-side.md), assuming remaining chip HP stays fixed. Manual settlements of unblocked chips 23–32 clear the estimated word because their effect draws depend on whether they hit. A supplied tie word lets projection resume.

[Round 10](https://github.com/masuexe/rockmanexe-reverse/blob/eeb47de/docs/exegp/notes/round10-stage.md) adds `Turn::for_stage` for controlled field values 0–4. This mode reads both Navi records and limits confirmed hits to the measured chips above. It stops forecasting later pairs when a manual step is needed. Bonuses for a matching Navi element, field and opposing weakness add before rounding. Electric attacks gain a bonus on fields 2 and 4. Field 2 reduces the accuracy limit by 15 unless the acting Navi is water. Chip 30 clears field 1 even on a miss. The initial field is a test input. How normal play selects it remains open.

[Round 11](https://github.com/masuexe/rockmanexe-reverse/blob/94e31e1/docs/exegp/notes/round11-fields.md) extends deck trials to holes (5) and poison (6). Programs 184–190 immediately set fields 1, 2, 3, 4, 6, 5 and 0 respectively. A later setter in the same pair supersedes the first. Holes block 31 programs based on the full effect word. Both changing the field and being blocked spend the attempt and one ordinary draw plus any tie draw. An HP override preserves these changes. Blocking alone does not verify the program’s normal effect. Special overrides remain outside the trial.

[Round 12](https://github.com/masuexe/rockmanexe-reverse/blob/87f426a/docs/exegp/ROUND12-ACCEPTANCE.md) adds a separate `Turn::field_phase` after the three pairs. Supply both living Navis’ HP **after** the intervening Navi actions. Apply any observed chip losses with `observe_chip` first. The editor accepts the two HP inputs on lava, grass and poison. It estimates chip HP from the three pairs alone. Poison affects the six selected positions, including spent ones. The terminal branch has no next word and does not decide a winner.

Round 13 adds separate operations for the Navi actions, automatic field settlement and reselection. Use [`Battle::advance`](../saito-gp-battle/src/continuity.rs) to enforce their order and scope. The manual inspector still ends at the observed field settlement.

With a local A89J image and a sibling knowledge base at `87f426a` or later, append `-- --include-ignored` to the turn tests. They compare 25 R8 actions, 96 R9 actions on 20 routes 180 R10 actions on 40 routes and 116 R11 actions on 28 routes. These continuous tests start from the opening decks and seed. Six additional R11 comparisons use controlled first tie words to check 27 actions with competing setters. The R12 test compares both Navis and all six selected positions for 798 field cases.

The [R7 follow-up](https://github.com/masuexe/rockmanexe-reverse/blob/10b0414/docs/exegp/notes/round7-live-initiative.md) documents the controlled comparisons. Run `cargo test -p exegp-compat --test initiative` for the self-contained vectors. Append `-- --include-ignored` with a sibling `rockmanexe-reverse` checkout or set `ROCKMANEXE_REVERSE_DIR` to check all 31 fixtures. The fixture test supplies effective records and observed later tie words, and accounts for the known KO cutoff in R7-B03.

- Chips 4 and 68 deal AP rounded down to a multiple of ten. Chip 52 triples that rounded amount. Damage stops at zero HP.
- Chip 119 restores raw AP up to the supplied ceiling. The two Navi attacks accept only the AP values tested for 200 and 239.
- Unsupported actions return an error. Call `observe` explicitly to continue from an external HP reading.

The [battle example](examples/battle.rs) checks the equipped deck in file 1 of the R4-S01 research save. It compares all 17 HP pairs, signed deltas and zero-based press indices against an independent capture. Sixteen amounts are computed given the actions and timing. Only the charge shot at press 101 requires an external HP observation. The capture counts frames from one after a warm-up frame at battle entry. Older traces contain one reading per 31-frame press cycle. The optional checker below records the exact frame of each HP change for both comparison samples.

Use disposable A89J and SRAM copies, a sibling checkout of [rockmanexe-reverse](https://github.com/masuexe/rockmanexe-reverse/tree/452ad63/docs/exegp/notes) with its mGBA dependency, and a fresh output directory. See `turn1-actions.md`, `attribution-status.md`, `navi-ap.md` and `round4-blind.md` for the action assignments. The final two hits come from slots 2 and 4. For the second turn see [isolated AP changes](https://github.com/masuexe/rockmanexe-reverse/blob/452ad63/docs/exegp/notes/round5-turn2-ap.md). Chips 5, 6, 16, 30, 31 and 239 accept only measured AP values.

```sh
export SAITO_EXEGP_ROM=/path/to/copy.gba
export SAITO_EXEGP_TEST_SAVE=/path/to/fixture.sav
out=$(mktemp -d)
python3 ../rockmanexe-reverse/scripts/exegp_r4_replay.py \
    --rom "$SAITO_EXEGP_ROM" --save "$SAITO_EXEGP_TEST_SAVE" \
    --fight 310 --out "$out/replay.json"
cargo run --locked -p exegp-compat --example battle -- "$out/replay.json"
```

### Replaying all five decks

Run this optional check from the workspace root with the same environment variables and the DSH Python scripts available.

```sh
PYTHONPATH=../rockmanexe-reverse/scripts python3 -B crates/exegp-compat/tools/check_round4.py --round5
```

With `--round5`, the checker compares both pointer lists, turn index and cycle-end frame with the fifth-round JSON at each HP event for the baseline and the slot 2/4 swap. It checks both slot arrays at the three selection frames and passes exact HP change frames, pre-frame generator words, observed selections and opponent setup IDs to the Rust verifier. Omit the flag for older fourth-round data.

The checker runs mGBA on temporary copies. It applies the four variants in emulator RAM at the chip folder before taking the normal battle entry route. It checks all eleven player records against the equipped entries and catalog, preserving empty slots and duplicate IDs. The Rust example checks the baseline and the held-out slot 2/4 swap using the same action schedule. The two hits at press indices 292 and 309 reverse their amounts. For R4-S02 through R4-S04 the checker compares the observed HP changes to the DSH JSON samples only. The other three variants use cycle-end HP checks only.

## Checks

```sh
cargo test --locked -p exegp-compat -p saito-gp-editor --all-targets
# Optional local check with SAITO_EXEGP_ROM and the disposable round-2 research fixture
SAITO_EXEGP_TEST_SAVE=/path/to/fixture.sav cargo test --locked -p exegp-compat -p saito-gp-editor --all-targets -- --ignored
```
