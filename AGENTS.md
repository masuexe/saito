# Saito Agent Collaboration Guide

## Release blocker — preserve player data (S-336)

In S-336, Windows Setup replaced the whole install folder, including players' only copy of `data/`. **A successful install can still be a data-loss failure.** Read the [incident and regression checklist](docs/S-336-windows-data-loss.md) before changing installers, packaging, updates, uninstall/cleanup, storage paths or migrations, and before publishing a release.

- Trace every directory the operation or its dependencies can replace, rename or remove. Include previous releases' defaults, custom pointers, portable installs and both channels. Treat unknown files under a player data directory as user-owned.
- Keep new profiles outside replaceable trees by default. Preserve existing locations and contents. If safe preservation cannot be verified, stop before replacement. Never silently switch to an empty profile, overwrite a recovery copy, or delete the only copy during rollback or cleanup.
- Reproduce the previous layout with disposable fixtures. Test success, failure and repeated upgrades. Check both file contents and the location the app will read. Never use a real player's profile for tests.
- Require the Windows reinstall checks in Release and Canary before distributing Setup. Verify every shipping architecture using that channel's actual installer. If an in-flight build predates the check, hold publication, test the original artifacts by ID, and match their SHA-256 hashes against the public downloads. A rebuild needs a new test. Report the evidence and any unverified paths.

## Stable release notes

- With each Stable version bump, commit `docs/releases/v<version>.md` for that exact tag. Compare the previous Stable tag to the release commit and summarize changes players will see. Omit Canary-only changes and internal work.
- Write the same highlights in Simplified Chinese, Japanese and Korean under three headings, in order, `## 简体中文`, `## 日本語`, `## 한국어`. Use natural game terminology for each language. Keep version numbers, game names and control inputs consistent.
- Start the Chinese section with up to five single-line `- ` bullets of at most 80 characters each, in plain text. The plaza QQ bot includes these bullets in the existing installer announcement. GitHub shows all three sections. After publishing, verify the release body and the single group announcement. Do not send a second copy.

## Issue & Feature Board (Tencent Docs SmartSheet)

The project uses a Tencent Docs SmartSheet to collect and track feature requests and bug reports from QQ community users. Agents can read and update the board directly via the `tencent-smartsheet` MCP server.

- **URL**: https://docs.qq.com/smartsheet/DY2Nzd210TEhibHdr
- **`file_id`**: `DY2Nzd210TEhibHdr`
- **`sheet_id`**: `t00i2h` (`智能表1`)
- **Views**:
  - `需求总表` (`v2JKhc`, grid view, all channels)
  - `正式版看板` (`vS21Im`, kanban view, grouped by `状态`, filtered to `版本通道 != Canary`)
  - `Canary 看板` (`vnXUX2`, kanban view, grouped by `状态`, filtered to `版本通道 = Canary`)
  - `saito 需求收集表` (`vrUXZz`, form view for community submissions)

### Key Fields

> Note: Keep exact Chinese field names and option texts when calling `tencent-smartsheet` tools.

| Field Name | field_id | Type | Description / Options |
| :--- | :--- | :--- | :--- |
| `需求标题` | `fkfKit` | text | Primary column (issue title) |
| `编号` | `fsl17x` | autoNumber | Auto-incrementing ID starting from `S-001` |
| `类型` | `f0JNov` | singleSelect | `新功能` / `Bug反馈` / `体验优化` / `其他` |
| `版本通道` | `fsh8ny` | singleSelect | `正式版` / `Canary` (channel split; `正式版` also covers shared cross-channel requests that will ship to Stable) |
| `状态` | `fzVaGp` | singleSelect | `待评估` / `待开发` / `开发中` / `已完成` / `暂不考虑` |
| `优先级` | `fsC14X` | singleSelect | `P0 紧急` / `P1 高` / `P2 中` / `P3 低` |
| `详细描述 / 复现步骤` | `fLw0GD` | text | Context, expected behavior, or reproduction steps |
| `截图` | `fbqdLX` | image | Screenshots (readable by agents via `image_value.items[].image_url`) |
| `附件链接` | `fk101U` | text | Direct download URL(s) (one per line) for non-image files such as replays, videos, or logs (hosted on R2, 30-day retention) |
| `贡献名单署名（选填）` | `fbCGWR` | text | Optional public credit handle chosen by the submitter (opt-in); empty means stay anonymous |
| `附件` | `fvfeZn` | attachment | Legacy attachments (unreadable via MCP; kept for historical records) |
| `创建人` | `fxO0vR` | createdUser | Auto-recorded submitter account (web UI & row-level self-edit permissions; omitted in MCP records) |
| `维护者备注` | `fikdq2` | text | Technical evaluation, fix summary, or rejection reason |
| `落盘版本` | `f5xFuf` | text | Release version tag (e.g. `v0.x.y`) that shipped this item; for Canary-only fixes completed before a Stable release, fill `canary` (or `v0.x.y-canary.N`) and update to `v0.x.y` only when merged/shipped in Stable |
| `提交时间` | `fFlBj3` | createdTime | Automatically recorded timestamp (web UI; omitted in MCP records) |

---

## Board-Driven Development SOP

1. **Triage**
   - Call `smartsheet_list_records` on `DY2Nzd210TEhibHdr` / `t00i2h`.
   - If a newly submitted record has an empty `状态`, set it to `待评估`. If `版本通道` is empty, classify it as `正式版` or `Canary` (use `Canary` for Canary-only features such as EXE1/OSS or Canary-specific regressions; use `正式版` for Stable issues and shared features).
   - **Reading screenshots**: For records with `截图` (`image_value.items[].image_url`), download the image to a scratch path with `curl -sSL -H "Referer: https://docs.qq.com/" -o <path> "<image_url>"` (the `Referer` header is required; direct requests return HTTP 403) and view it with `read_file`.
   - **Reading non-image attachments**: For records with `附件链接` (`fk101U`), download each URL to a scratch path with `curl -sSL -o <path> "<url>"` (public direct links, no auth/Referer required; note 30-day R2 retention). Inspect videos/logs with `read_file` (or `ffmpeg` frame extraction if needed) and analyze/reproduce replay files against the codebase.
   - Note that SmartSheet record comments and legacy `附件` (`fvfeZn`) files are not readable via `tencent-smartsheet` MCP.
   - Evaluate feasibility and impact against the codebase; after user confirmation, update `状态` (`待开发` or `暂不考虑`), `优先级`, and `维护者备注`.
2. **Develop**
   - Before implementing a specific item (e.g., `S-002`), call `smartsheet_update_records` to set its `状态` to `开发中`.
3. **Resolve**
   - Always include the board item ID (e.g., `(S-002)`) in the git commit message.
   - **Opt-in contributor attribution**: Check `贡献名单署名（选填）` (`fbCGWR`) on the resolved board record(s). Only when the submitter explicitly provided a non-empty handle, append a Git trailer to the commit body:
     - `Reported-by: <handle>` for `Bug反馈`
     - `Suggested-by: <handle>` for `新功能`, `体验优化`, or `其他`
     - Reserve `Co-authored-by:` strictly for actual code co-authors.
     - If `贡献名单署名（选填）` is empty, leave the submitter anonymous — never infer or copy names from `创建人` (`fxO0vR`) or QQ/WeChat nicknames.
   - After implementation, passing build/test verification, and committing, update `状态` to `已完成` and record the commit hash (e.g., `commit abc603f`) plus a concise summary in `维护者备注`. For `Canary` items resolved on `main` (not yet shipped in Stable), fill `落盘版本` with `canary` (or `v0.x.y-canary.N`). When cutting a Stable GitHub release, batch-fill `落盘版本` (`v0.x.y`) for all `已完成` rows with `版本通道 != Canary` whose `落盘版本` is still empty (and update any previously `canary`-tagged items that are actually graduating into this Stable release).
4. **Safety Constraints**
   - Never delete community-submitted records.
   - Only update maintainer fields (`版本通道`, `状态`, `优先级`, `维护者备注`, `落盘版本`); preserve original submission content, submitter information, and `贡献名单署名（选填）` (never populate or edit it without the submitter's explicit consent).

---

## ROM Reverse-Engineering Knowledge Base (`rockmanexe-reverse`)

Shared Rockman EXE / Battle Network, DoJa, and Star Force reverse-engineering findings live in `https://github.com/masuexe/rockmanexe-reverse` (local sibling checkout: `../rockmanexe-reverse` or `$ROCKMANEXE_REVERSE_DIR`). Follow the `rockmanexe-reverse` skill for the full lookup/disasm/write-back workflow.

Key invariants:
- Check `../rockmanexe-reverse` before disassembling ROMs so verified symbols and mechanics are reused directly instead of redone.
- Push newly verified symbols and notes back to `origin main`, and never stage ROMs, save dumps, or local `/home/...` paths (the repository is public).
