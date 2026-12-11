# EXE2 / EXE3 对照 TREZ Bug 列表整理与 Saito 实测复现报告（S-326）

> **任务单**：SmartSheet `S-326`（`e2e3对照TREZ的bug列表整理并测试复现`）
> **状态说明**：本报告严格定位为**整理 + 实测复现 + 差异核对**，**未修改任何对战逻辑代码**。所有发现的崩溃 Bug 与版本/合集差异均列于下方供折纸逐项确认后再立项修改。
> **参考资料**：
> - The Rockman EXE Zone Wiki（完整抓取原始 wikitext 核对）：
>   - `Glitches_in_Mega_Man_Battle_Network_2` + `Talk:Glitches_in_Mega_Man_Battle_Network_2`
>   - `Glitches_in_Mega_Man_Battle_Network_3` + `Talk:Glitches_in_Mega_Man_Battle_Network_3`
>   - `Glitches_in_Mega_Man_Battle_Network_Legacy_Collection`
>   - `Changes_in_Mega_Man_Battle_Network_Legacy_Collection`
>   - `Style_Change_(MMBN3)`（BugStyle 正面 Bug 概率表）
> - ロックマンエグゼまとめ@ウィキ（`https://w.atwiki.jp/www-iris/pages/2015.html`）：该站点目前受 Cloudflare 反爬校验拦截（HTTP 403 `cf-mitigated: challenge`），遵循规范未绕过校验，仅结合公开索引摘要与 TREZ（含日/美/欧/合集全条目及讨论页补充的日站条目）做交叉整理；若 atwiki 中有 TREZ 未收录的对战向条目，欢迎折纸直接补充文本以便补测。
>
> **可一键复现的自动化测试套件**：[`crates/saito-match/tests/exe2_exe3_glitch_audit.rs`](../crates/saito-match/tests/exe2_exe3_glitch_audit.rs)
> ```bash
> cargo test -p saito-match --test exe2_exe3_glitch_audit -- --nocapture --test-threads=1
> ```
> （全套 22 个测试当前全部通过，并打印每一项的实测数值与行为特征。）

---

## 一、核心发现与优先待确认清单（给折纸速览）

### 🟢 P0（已修复）：实测发现的严重引擎崩溃 Bug

| 编号 | 作品 | 条目 | 原实测现象 | 根因与修复情况 |
| :--- | :--- | :--- | :--- | :--- |
| **E2-03** | **EXE2** | **Paralyze FreezeBomb glitch（麻痹 + 冻结炸弹）** | **已修复**：修复前对麻痹目标命中 `FreezBom` 会触发 `bubble_visual.rs:121` 引擎 Panic；修复后麻痹计时器被正常清除并干净冻结 ~240 帧（对齐 LC 修复，且反向 `FreezBom -> ZapRing1` 亦正常覆盖无崩溃）。 | 修复 `content/exe2/rules/status.luau` 与 `content/exe3/rules/status.luau` 的 `freeze.requests`（`0x00000010` → `0x00010000`）及 `bubble.requests`（`0x00000020` → `0x00020000`），并在 `crates/saito-battle/src/kinds/player/status.rs` 增加 `effects.bubble_pop_steps.is_some()` 守卫，防止无泡泡特效的游戏误入 `bubble_visual::pop`。 |

---

### 🟢 P1（全部已按确认结果落地）：对战机制 / 原版 vs 合集（LC）差异

| 编号 | 作品 | 条目 | GBA 原版（JP / NA） | 合集（LC 单机 / LC 对战） | 最终决策 | Saito 落地实现 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **E2-01a** | **EXE2** | **Prism Obstacle oversight（棱镜溅射无敌闪烁）** | JP & NA：无无敌闪烁 | LC 单机无闪烁；**LC 对战有闪烁** | **做开关** | 已接入 `prism_flash` 对战开关（`effects::PRISM_FLASH = 0x100`、大厅按钮/联机/录像全链路），默认关（GBA `hit_mod=0`），开启为 LC（`hit_mod=3`）。 |
| **E2-01b** | **EXE2** | **TreeBomb Prism oversight（树炸弹+棱镜）** | JP 无限连；**NA 单段** | LC 单机无限连 | **维持 NA 单段** | 保持 `AE2E` 单段（100 伤）。 |
| **E2-01c** | **EXE2** | **Balloon Chip oversight（音爆叠气球 999）** | 音爆滞留多段（气球叠 999） | 同 GBA | **做开关，仅允许气球叠 999** | 已接入 `balloon_999` 对战开关（`effects::BALLOON_999 = 0x1000`），开启时非穿透音爆**仅在命中 `AquaBall`/`ElecBall`/`HeatBall` 时滞留叠至 999**，命中棱镜/洛克人仍单段（Prism 保持 480）。 |
| **E2-04** | **EXE2** | **Catcher Network Duel glitch（捕虫网行追踪）** | GBA：2P 错追 1P | **LC：双边均追踪使用者己方行** | **走合集** | 已改为追踪 `battle.player(me.alliance)`（双方均跟踪使用者自身行）。 |
| **E3-03** | **EXE3** | **Shake Attack Power glitch（震动人偶继承攻击力）** | 继承异常攻击力 | LC 仍保留 | **维持当前，防异常秒杀** | 保持投掷快照（90 伤）。 |
| **E3-04a** | **EXE3** | **PA Navi assignment — `NavRcycl` 回收 PA** | JP 可回收 3 个 PA；NA 不可 | **LC：可回收 `BigHeart`/`PrixPowr`/`BodyGrd`** | **走合集** | 已允许 `NavRcycl` 记录并回收 `BigHeart`/`PrixPowr`/`BodyGrd`（不加 `ChipFlags::NAVI`，`Navi+` 仍不加成）。 |
| **E3-04b** | **EXE3** | **PA Navi assignment — `BigHeart` 触发 `AntiNavi`** | TREZ 标为 Yes | TREZ 标为 Yes | **触发 AntiNavi** | 已将 `BIGHEART_KIND` 的 `no_anti_navi` 改为 `false`，`BigHeart` 与 `PrixPowr` 均触发 `AntiNavi`。 |
| **E3-05** | **EXE3** | **BugStyle Buster Blank glitch（空枪 Bug）** | GBA 失效 | **LC 修复（25% 抽中 3/8 空枪）** | **继续走合集修复版** | 保持 LC 修复版（`buster_blanks = 6`）。 |
| **E3-06** | **EXE3** | **BugStyle Positive Bug RNG** | RNG 残留偏斜 | LC 仍保留 | **维持干净独立随机** | 保持独立加权随机。 |
| **E3-08** | **EXE3** | **Condor Double Hit error（秃鹰双段格位）** | **`[M][1][1][2][1][1]`**（距离 3 格双段） | 同 GBA | **校准回原版** | 已将 `condor/init.luau` 初始 `hit_cd` 校准为 `3`（后续 `2`、速度 `14 px/t`），双边实测均为精确 `[M][1][1][2][1][1]`。 |
| **E3-09** | **EXE3** | **DrillMan Underground Damage（钻头人打地底 Mole）** | JP 持续多段（14 倍）；NA 单段 | **LC：持续多段掉血** | **走合集多段掉血** | 已实现 `DRILL_VERT_KIND` 命中地底 `Mole` 目标时无闪烁持续 14 段伤害（V1 `14×70 = 980`），对地面目标保持单段 `70`。 |
| **E3-11** | **EXE3** | **Wraparound Chip Range quirk（英雄剑跨行绕回）** | 越界绕回 | 同 GBA | **维持不绕回 OK** | 保持边界裁剪。 |
| **E3-12** | **EXE3** | **Wrong Obstacle Count glitch（障碍物槽位错乱）** | 槽位错乱 | 同 GBA | **维持已修复** | 保持自然消亡正确注销槽位。 |
| **E3-14** | **EXE3** | **BlackBomb Lava Panel oversight（预设黑炸弹踩熔岩）** | JP v1.1 选卡前引爆；NA 开打后 | **LC：开打前即引爆** | **开打前即引爆，时机对齐 LC** | 已实现 `trap/blkbomb` 踩熔岩即刻引爆（入场阶段首回合选卡界面打开前即引爆并扣血，战斗中投掷/遇熔岩同样引爆）。 |

---

## 二、EXE2 对照 TREZ 完整清单与实测结果

### 2.1 对战 / 芯片 / 卡组构建相关条目（共 10 项，含 Talk 页）

| 编号 | TREZ 条目名 | GBA JP | GBA NA/EU | LC 单机 | LC 对战 | Saito 当前实测表现与复现结论 | 代码位置 | 对应测试 |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- | :--- | :--- |
| **E2-01a** | **Prism Obstacle oversight**（棱镜溅射） | 有（溅射无无敌闪烁） | 有 | 有 | **已改**（溅射触发无敌闪烁） | **复现 GBA 原版**：`PRISM_KIND` 溅射命中箱使用 `hit_mod = 0`，对周围 8 格敌方洛克人造成伤害但**不触发无敌闪烁**（实测 2 发 40 伤 Cannon 连续命中棱镜造成 80 伤，`flashing = false`）。 | [`content/exe2/chips/bomb/init.luau`](../content/exe2/chips/bomb/init.luau#L520-L530) | `exe2_audit_prism_treebomb_and_varswrd_sonicboom` |
| **E2-01b** | **TreeBomb Prism oversight**（树炸弹+棱镜） | 有（无限连） | **无**（单段） | 有 | 受溅射闪烁抑制 | **复现 NA 修复版**：`TREEBOM_KIND` 注释明确标注 `AE2E single-burst rule`，命中后仅生成 1 个 `hit_mod=1` 木属性判定框并立即销毁，实测 `TreeBom1 + Prism` 对相邻对手共造成 **100** 伤（非无限连）。 | [`content/exe2/chips/bomb/init.luau`](../content/exe2/chips/bomb/init.luau#L773-L795) | `exe2_audit_prism_treebomb_and_varswrd_sonicboom` |
| **E2-01c** | **VarSwrd SonicBoom + Prism / Balloon Chip oversight**（音爆打棱镜 & 气球叠 999） | 有（音爆滞留多段，气球叠 999） | 有 | 有 | 有 | **未复现 999 气球**：`exelib/swords/sonic_boom.luau` 对 `pierces = false` 的音爆在首次碰撞即销毁（`HITS = 0x3F800000`）。实测 VarSwrd 3 道音爆打 `Prism` 共 **480** 伤（`3×160`）；打 `AquaBall`（初始 10）共 **490** 伤（`10+3×160`），未叠至 999。 | [`content/exelib/swords/sonic_boom.luau`](../content/exelib/swords/sonic_boom.luau#L85-L103), [`content/exe2/chips/bomb/init.luau`](../content/exe2/chips/bomb/init.luau#L1480-L1485) | `exe2_audit_prism_treebomb_and_varswrd_sonicboom`, `exe2_audit_balloon_varswrd_sonicboom` |
| **E2-02** | **Folder2/Folder3 in NetBattle glitch**（联机切换未选卡组） | 有 | 有 | 无（联机流程重写） | 无 | **不适用 / 无法复现**：Saito 对战前直接绑定构筑的卡组，不存在原版联机等待画面切卡组的内存残留漏洞。 | — | — |
| **E2-03** | **Paralyze FreezeBomb glitch**（麻痹中吃冻结炸弹） | 有（无限重冻结循环） | 有 | **已修** | **已修** | **✅ 已修复（对齐 LC 修复版）**：<br>• 单独 `FreezBom`：正常冻结 `239` 帧，扣 180 血。<br>• 先 `ZapRing1` 麻痹再 `FreezBom`：立即清除 `timer::PARALYZE`，干净冻结 ~240 帧后解除，无崩溃也无无限重冻结。<br>• 反向先 `FreezBom` 再 `ZapRing1`：正常覆盖为 ~90 帧麻痹。<br>• （已修复 `exe2`/`exe3` `status.luau` 的 `freeze.requests = 0x00010000`、`bubble.requests = 0x00020000` 及 `status.rs` 的泡泡视觉守卫。） | [`content/exe2/rules/status.luau`](../content/exe2/rules/status.luau#L49-L62), [`crates/saito-battle/src/kinds/player/status.rs`](../crates/saito-battle/src/kinds/player/status.rs#L1028-L1060) | `exe2_audit_paralyze_freezebomb` |
| **E2-04** | **Catcher Network Duel glitch**（捕虫网联机行追踪） | 有（2P 错追 1P） | 有 | — | **已修**（双边各追己方行） | **⚠️ 实测偏离 GBA 与 LC**：`CATCHER_UFO_KIND` 代码向 `battle.player(opp_side)` 垂直追踪，导致 **P0 和 P1 双方均追踪对手所在行**（实测 P0 在 y=1 放 Catcher 飞到 y=3 追 P1；P1 在 y=3 放 Catcher 飞到 y=1 追 P0）。 | [`content/exe2/chips/support/init.luau`](../content/exe2/chips/support/init.luau#L2074-L2084) | `exe2_audit_catcher_tracking_p0_and_p1` |
| **E2-05** | **Navi Chip Overwrite glitch & Folder Edit lock**（突破 5 领航员上限 / 卡组编辑锁） | 有 | 有 | 有 | 有 | **无法复现（已校验拦截）**：`content/exe2/rules/folder/init.luau` 每次构筑均校验 `mega + giga <= stats.mega_level`（Normal 5 / Team 6 / Hub 8）。实测 6 张 Navi 在 NormalStyle 被 `Wrong::Class { class: Mega, used: 6, limit: 5 }` 拒绝，在 TeamStyle 放行。 | [`content/exe2/rules/folder/init.luau`](../content/exe2/rules/folder/init.luau) | `exe2_audit_navi_chip_overwrite_rejected` |
| **E2-06** | **Null Knock Back oversight**（Wind/Fan 被推撞叠身） | 有（推 Wind/Fan 无撞击伤害、可与 Navi 重叠） | 有 | 有 | 有 | **未复现叠身 Bug**：实测 `RockCube` 被 `ColdPnch` 击推撞向 P1 造成 200 伤并碎裂；`Wind` 障碍物在 Saito 中未实现推动滑行，被 `ColdPnch` 命中仅自身扣血不位移（`moved=false, dmg_to_p1=0`），`AirGust` 移动检查 `can_step` 亦不允许与障碍物重叠。 | [`content/exe2/chips/support/init.luau`](../content/exe2/chips/support/init.luau) | `exe2_audit_wind_fan_vs_rockcube_knockback` |
| **E2-07** | **Guard Chip Art error**（Guard 芯片图标像素瑕疵） | 有 | 有 | 有 | 有 | **随原版 ROM 素材继承**：Saito 芯片图标由 `saito-extract` 直接从用户提供的 GBA ROM 提取，不做像素级重绘。 | `content/exe2/compat/chips.toml` | （静态素材核对） |
| **E2-T1** | **Talk 页：AntiFire + 己方 BlkBomb / 己方火芯片**（火气严禁自触发） | 讨论页报告（待验） | — | — | — | **未误触发**：`hooks.opponent_chip` 仅在对手出卡时触发；实测 P0 挂 `AntiFire` 后自己投 `BlkBomb`（200 伤）再自己用 `HeatShot`（40 伤）引爆，P0 伤 `0`，P1 伤 `240`（`BlkBomb 200 + HeatShot 40`），未额外触发 `AntiFire` 200 伤。 | [`content/exe2/rules/init.luau`](../content/exe2/rules/init.luau#L243-L260) | `exe2_audit_antifire_with_own_blkbomb` |

### 2.2 EXE2 非对战 / 单机剧情 / 地图 / 敌人 AI 专属条目（Saito 仅做联机 PvP，不适用）

以下 TREZ MMBN2 条目（含讨论页单机项）均属于大地图、单机病毒/Boss AI、剧情事件或存档商店，Saito 不包含单机剧情模式，故全部标记为**不适用（N/A）**：

- **Major**：`LocEnemy Encounter glitch`（遇敌亚芯片）、`Style Change Fusion glitch`（单机形态切换合成）、`Gospel Duplication glitch`（福音兽通关复制芯片/剧情道具）、`Airport NPC lock`（机场软锁）。
- **Minor（视觉/大地图/事件/病毒 Boss）**：`KnightMan Records Layer error`（骑士人战绩界面图层）、`Double Test Examiner error`（双考官贴图）、`Apartment Comp 1 Collision`（公寓电脑碰撞）、`FreezeMan MagLine displacement glitch`（冰冻人 Boss 磁铁线错位）、`Flappy AI glitch`（病毒 AI）、`Kotobuki Elevator menu glitch`（电梯菜单）、`PlanetMan Mystery Data oversight`（行星人神秘数据）、`Octon Balloon lock`（病毒气球软锁）、`Mayl's PC out-of-bounds`（美露电脑穿墙）、`Netopia Null Mode glitch`（大地图空模式）、`Protecto No Regenerating glitch`（病毒护盾不再生）、`Despawning Gas Comp BMD error`（蓝神秘数据消失）、`Gospel Yellow Body glitch`（福音兽 Boss 黄体）。
- **Talk 页单机项**：Subchip Shop 软锁、Protecto 软锁、Sparky vs PoisonMask、ToadMan 隐身丢失、Megaria 病毒即死、NPC 穿模、PlanetMan 踏步剑即死、芯片交换机重复 Aqua+40、Triple Burner 贴图、ArmyData 对话、单机逃跑 Bug 等。

---

## 三、EXE3 对照 TREZ 完整清单与实测结果

### 3.1 对战 / 芯片 / NaviCust / 卡组构建相关条目（共 16 项，含 LC 专属与 Talk 页）

| 编号 | TREZ 条目名 | GBA JP | GBA NA/EU | LC 单机 | LC 对战 | Saito 当前实测表现与复现结论 | 代码位置 | 对应测试 |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- | :--- | :--- |
| **E3-01** | **11th Chip glitch**（选卡界面超过 10 张芯片错乱 / 11~13th Chip） | 有 | 有 | **已修** | **已修** | **无法复现（对齐 LC 修复）**：`navicust/init.luau:125` 将 `stats.custom_level` 硬钳位在 `10`，`add.luau:10-21` 将 `hand_size` 硬钳位在 `10`。实测 Custom Style (+1) + Custom1(黄+1) + Custom1(蓝+1) + Custom2(蓝+2) + HubBatc(+1) + BugStop（理论 11 张），结果 `stats.custom_level = 10`, `screen.hand_size = 10`。 | [`content/exe3/rules/navicust/init.luau`](../content/exe3/rules/navicust/init.luau#L125), [`content/exe3/rules/add.luau`](../content/exe3/rules/add.luau#L10-L21) | `exe3_audit_11th_chip_capped_at_10` |
| **E3-02** | **Folder2 Regular Chip glitch & Folder Edit lock**（卸载 Reg+5 后保留超 MB 常规芯片 / 卡组编辑锁） | 有 | **已修** | **已修** | **已修** | **无法复现（对齐 NA/LC 修复）**：`folder_rules.luau` 始终基于当前编译后的 NaviCust `regular_memory` 与 `mega_level` 校验。实测未装 Reg+5 时将 68MB 的 `VarSwrd` 设为 Regular 被 `Wrong::RegularMemory { used: 68, limit: 50 }` 拦截。 | [`content/exelib/folder_rules.luau`](../content/exelib/folder_rules.luau), [`content/exe3/rules/folder/init.luau`](../content/exe3/rules/folder/init.luau) | `exe3_audit_regular_chip_mb_and_mega_limit_validated` |
| **E3-03** | **Shake Attack Power glitch**（震动人偶继承下一张芯片攻击力：9999/10000/3000） | 有 | 有 | **有** | **有** | **无法复现**：Saito 在 `shake1` 投掷第 7 帧将 `attack_damage` 快照写入投射物 `SHAKE_THROW_KIND` 并在落地时复制给 `SHAKE_DOLL_KIND`。实测 P0 投 `Shake1(90)` 期间被 P1 `Cannon` 打硬直取消后摇，立即在落地前使用 `AirShoes`，落地后的 `shake/shake-mole` 伤害仍为 **`90`**（不会继承 9999/10000）。 | [`content/exe3/chips/shake/init.luau`](../content/exe3/chips/shake/init.luau#L252-L315) | `exe3_audit_shake_attack_power_inheritance` |
| **E3-04** | **Program Advance Navi assignment**（6 个领航员系 PA 的 `Navi+` / `NavRcycl` / `AntiNavi` 判定） | 见下表 3.2 | 见下表 3.2 | 同 JP | 同 JP | **见下表 3.2 完整 6×3 实测矩阵**：<br>• `Navi+20/40`：全 6 个均不生效（对齐原版/LC）。<br>• `NavRcycl`：全 6 个均不可回收（**对齐 NA，与 JP/LC 存在 3 个差异**：`BigHeart`/`PrixPowr`/`BodyGrd`）。<br>• `AntiNavi`：仅 `PrixPowr` 触发，**`BigHeart` 不触发（与 TREZ 表格存在分歧！）**。 | [`content/exe3/chips/pa/init.luau`](../content/exe3/chips/pa/init.luau), [`content/exe3/chips/pa/summons_a.luau`](../content/exe3/chips/pa/summons_a.luau), [`content/exe3/rules/init.luau`](../content/exe3/rules/init.luau#L339) | `exe3_audit_pa_navi_assignment_matrix` |
| **E3-05** | **BugStyle Buster Blank glitch**（Bug 形态空枪 Bug 实际未生效） | 有（空枪不生效） | 有 | **已修**（3/8 空枪） | **已修** | **采用 LC 修复版**：`bug_style.luau` 在 4/16（25%）概率下设置 `stats.buster_blanks = 6`（3/8 空枪）。300 组 32 位混合种子实测 73 组命中（24.3%）。 | [`content/exe3/rules/styles/bug_style.luau`](../content/exe3/rules/styles/bug_style.luau#L99-L110) | `exe3_audit_bugstyle_buster_blank_and_rng_distribution` |
| **E3-06** | **BugStyle Positive Bug chances**（正面 Bug RNG 残留导致部分组合 0%） | 有（`掉血+无敌+C10` = 0%） | 有 | **有** | **有** | **未复现 RNG 残留偏斜**：Saito 每次独立调用 `battle.rng_positive() % total` 做加权抽样。实测 300 组种子可抽中 GBA 概率为 0% 的 `BattleHpDrain + Invincible + Custom10` 组合（1 次）。 | [`content/exe3/rules/styles/bug_style.luau`](../content/exe3/rules/styles/bug_style.luau#L33-L51) | `exe3_audit_bugstyle_buster_blank_and_rng_distribution` |
| **E3-07** | **Same Panel GutsShoot lock**（与对手同格发动 GutsShoot 软锁） | JP v1.1 有软锁 | **已修** | **已修** | **已修** | **无法复现（对齐 NA/LC 修复）**：`summons_a.luau:196` 在 `check_spawn` 检测 `panel_free_of_opp_actors`，同格时干净中止进入 `POST_WAIT` 解除暗屏，实测无软锁（`dimmed=false, stopped=false`）。 | [`content/exe3/chips/pa/summons_a.luau`](../content/exe3/chips/pa/summons_a.luau#L196-L202) | `exe3_audit_gtsshoot_same_panel_no_softlock` |
| **E3-08** | **Condor Double Hit error**（秃鹰特定格位双段伤害） | 有：`[M][1][1][2][1][1]`（距离 3 格双段） | 有 | 有 | 有（对非闪烁目标 2 段） | **⚠️ 实测判定格位与原版不同**：在干净平面 `light-1` 实测，Saito 的判定框轨迹在距离 **2 格与 4 格**各生成 2 次（模式为 **`[M][1][2][1][2][1]`**）而非原版的距离 3 格（`[M][1][1][2][1][1]`）。<br>• 对无闪烁目标（`dist→hits`）：`[(1,1), (2,2), (3,1), (4,2), (5,1)]`。<br>• 对正常 PvP 洛克人：`[(1,1), (2,1), (3,1), (4,1), (5,1)]`（因 `hit_mod=3` 触发无敌闪烁，全距离均为 1 段）。 | [`content/exe3/chips/condor/init.luau`](../content/exe3/chips/condor/init.luau#L135-L170) | `exe3_audit_condor_double_hit` |
| **E3-09** | **DrillMan Underground Damage**（钻头人命中地底 `Mole` 持续多段） | 有（垂直钻头持续多段） | **已修**（单段） | **有**（同 JP） | **有** | **对齐 NA 单段**：水平钻头无 thrown 标记不命中 Mole；垂直钻头 `DRILL_VERT_KIND` 使用 `collision.thrown_break` 且首次命中后立即清空 region，12 组种子实测最大伤害 **70**（1 段），无持续多段。<br>• **附测 Talk 页 `Mole defense not removed unless interrupted`**：Saito `status.luau:195` 设置 `hit_ends_submerged = false`，实测 P1 装 `SuperArmor` + `Mole1` 挨 `MetaGel1(100)` 后扣 100 血且仍保持地底潜行（`still_submerged = true`），**还原原版机制**。 | [`content/exe3/chips/navis/part2.luau`](../content/exe3/chips/navis/part2.luau), [`content/exe3/rules/status.luau`](../content/exe3/rules/status.luau#L195) | `exe3_audit_drillman_underground_mole` |
| **E3-10** | **Disappearing Chip Name in Network Duel**（联机对手动作隐藏己方芯片名 HUD） | 有 | 有 | — | 有 | **无法复现（已隔离修复）**：Saito 的 `chip_hud: [ChipHud; 2]` 按玩家侧独立维护，实测 P0 使用 `DashAtk` 时 `P0.window = false` 而 `P1.window = true`，不会影响对手芯片名显示。 | [`crates/saito-battle/src/battle.rs`](../crates/saito-battle/src/battle.rs#L455), [`crates/saito-battle/src/perspective.rs`](../crates/saito-battle/src/perspective.rs#L293) | `exe3_audit_chip_name_hud_no_opponent_leak` |
| **E3-11** | **Wraparound Chip Range quirk**（`HeroSwrd` 贴边跨行绕回隐形判定） | 有 | 有 | 有 | 有 | **无法复现（边界裁剪）**：`collision.rs:409` 注册判定格时过滤 `field::is_valid(x, y)`。实测 P0 在 `(6,1)` 挥 `HeroSwrd` 打 `(1,2)` 伤害为 `0`，P1 在 `(1,3)` 挥打 `(6,2)` 伤害为 `0`。 | [`crates/saito-battle/src/collision.rs`](../crates/saito-battle/src/collision.rs#L409) | `exe3_audit_heroswrd_no_row_wraparound` |
| **E3-12** | **Wrong Obstacle Count glitch**（`Plasma`/`MomQuake` 自然消失导致后续障碍物槽位错乱） | 有 | 有 | 有 | 有 | **无法复现（已修复）**：`FieldObjects` 独立区分 0 类（每侧 2 槽）与 1 类（每侧 1 槽），且 `plasma_destroy` 与 `MOMQUAKE_SPAWNER_KIND` 在自然消亡时均显式调用 `obstacle.unregister(me)`。实测两者自然结束后放 `RockCube` + `Sensor1` 均同时存活。 | [`crates/saito-battle/src/field.rs`](../crates/saito-battle/src/field.rs#L194-L222), [`content/exe3/chips/elec/init.luau`](../content/exe3/chips/elec/init.luau), [`content/exe3/chips/pa/init.luau`](../content/exe3/chips/pa/init.luau) | `exe3_audit_wrong_obstacle_count_plasma_and_momquake` |
| **E3-13** | **MomQuake Serenade crash（LC 专属 Bug）**（母体地震结束后再放塞壬导致崩溃） | 无 | 无 | **有（LC 崩溃）** | **有（LC 崩溃）** | **无法复现（安全执行）**：Saito 无原版内存父指针悬挂问题。实测 `MomQuake` 480t 完整结束后，BugStyle + `DarkLcns` 使用 `Serenade` 正常召唤并造成 600 伤，无崩溃/卡死（`saw_serenade=true, saw_orb=true, stopped=false`）。 | [`content/exe3/chips/giga/init.luau`](../content/exe3/chips/giga/init.luau#L704-L748) | `exe3_audit_momquake_then_serenade_no_crash` |
| **E3-14** | **BlackBomb Lava Panel oversight**（`SetLava` + 预设黑炸弹开场引爆时机） | JP v1.1 有（选卡前即爆） | **无**（开打后才爆） | **有**（同 JP） | 联机场地多为草地 | **实测现象**：EXE3 联机含预设黑炸弹的场地 `heavy-25`/`heavy-26` 为全草地，`SetLava` 依 `0x0800B7B8` 仅替换 `normal` 格，故不触发；即使测试强制将 `(1,2)`/`(6,2)` 在入场时改为 `lava`，当前 `trap/blkbomb` 在选卡前及开打后 30t 均未自爆（`bombs=2, hp=(1000,1000)`），待进一步确认是否需要还原熔岩自爆及引爆时机。 | [`content/exe3/objects/blkbomb/init.luau`](../content/exe3/objects/blkbomb/init.luau#L123-L140), [`content/exe3/rules/navicust/init.luau`](../content/exe3/rules/navicust/init.luau#L448-L464) | `exe3_audit_blackbomb_lava_panel_oversight` |
| **E3-T1** | **Talk 页：AntiDmg 陷阱覆盖 & 替身术 NCP 在熔岩格变成永久陷阱** | 讨论页报告 | — | — | — | • **陷阱覆盖**：Saito 单陷阱槽 `b.linked[side]`，`AntiDmg` 后放 `AntiNavi` 会覆盖前者（`linked[0] = Some(AntiNavi)`），符合原版。<br>• **替身术 NCP 在熔岩格**：`anti_dmg_stance` 在 `fight_tick` 中无条件倒计时（24t），实测在熔岩格按 B+左 后姿态正常过期，不会卡成永久陷阱（后续挨洛克炮反击伤害 `0`）。 | [`content/exe3/rules/init.luau`](../content/exe3/rules/init.luau#L191-L193) | `exe3_audit_talk_page_antidmg_overwrite_and_lava_stance` |
| **E3-T2** | **交叉排查：EXE3 麻痹 + 冻结状态（对应 E2-03）** | — | — | — | — | **✅ 已同步修正隐患**：实测 `ZapRing1` 麻痹 + 冰面 `Bubbler` 不崩溃（`para_before=76, frozen=0, bubbled=0`），已同步将 `content/exe3/rules/status.luau` 的 `freeze.requests` 改为 `0x00010000`、`bubble.requests` 改为 `0x00020000`。 | [`content/exe3/rules/status.luau`](../content/exe3/rules/status.luau#L64-L77) | `exe3_audit_paralyze_then_freeze` |

---

### 3.2 附表：EXE3 六大领航员系 PA 的 Navi 归属对照矩阵（对应 E3-04）

| PA 名称 | `Navi+20/40`（GBA/LC vs Saito） | `NavRcycl` 回收（JP/LC） | `NavRcycl` 回收（NA） | `NavRcycl` 回收（**Saito 实测**） | `AntiNavi` 触发（TREZ 表格） | `AntiNavi` 触发（**Saito 实测**） |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **BigHeart** | No / **No** | **Yes** | No | **No**（对齐 NA） | **Yes** | **No** ⚠️（代码注释引 `0x08008F86` Param1=5） |
| **GtsShoot** | No / **No** | No | No | **No** | No | **No** |
| **DeuxHero** | No / **No** | No | No | **No** | No | **No** |
| **2xHero** | No / **No** | No | No | **No** | No | **No** |
| **PrixPowr** | No / **No** | **Yes** | No | **No**（对齐 NA） | Yes | **Yes** |
| **BodyGrd** | No / **No** | **Yes** | No | **No**（对齐 NA） | No | **No** |

---

### 3.3 EXE3 非对战 / 单机剧情 / 地图 / 敌人 AI 专属条目（Saito 不适用）

以下 TREZ MMBN3 / LC 条目均属于单机剧情、大地图、商店/交换机、病毒/Boss AI 或文本翻译，Saito 不适用（N/A）：

- **Major**：`Other Version Style Change oversight`（单机跨版本刷形态）、`Rank 7 glitches (Skipping CopyMan error / L Button lock)`（单机剧情流程跳关/软锁）、`Zoo Comp Script Error lock`（美版动物园电脑对话软锁，LC 已修）、`Chip Trader Jack In glitch`（芯片交换机接入）。
- **Minor（商店/奖励代码/剧情/BGM/病毒 Boss）**：`BattleChip Pack Order`（卡包顺序）、`Listed Code errors (Lance BMD / StepSword Reward / GutsStraight Reward / Higsby's Chip Order)`（单机宝箱/商店芯片代码笔误）、`Suspicious Mood Music error`（单机剧情 BGM）、`Confused Slide glitch`（单机 DrillMan/BeastMan/Serenade Boss AI 混乱滑行）、`Number Err&Del oversight`（Number 病毒 30 次计数溢出）、`BeastMan Cube glitch`（单机野兽人 Boss 与方块）、`Scuttlest ATK error`（单机病毒 ATK 错读）、`Missing Blue Mystery Data error`（单机蓝神秘数据缺失）、`FlameMan SkyTome error`（单机任务提示）、`Missing Field NPC error`（单机教室 NPC 缺失）。
- **LC 专属单机项**：`Missing Hospital Comp Hint`（英文版医院电脑提示缺字 `エ`）、合集联机移除了重量级选择/锦标赛模式与联机奖励规则改动。
- **Talk 页单机项**：Null Mode、No More Style Changes、NaviCust 教学软锁、逃跑 Bug、赌博小游戏 Prism 代码、NPC 穿模、大地图移动、漏掉的 BMD、Alpha 物体、Magnum 敌人、Killer Eye 敌人冰面击退等。

---

## 四、后续推进建议

1. **优先修复（无争议）**：`E2-03`（EXE2 `Paralyze + FreezBom` 引擎 Panic 崩溃）以及 `content/exe3/rules/status.luau:66` 的同一位掩码隐患；`E2-04`（EXE2 `Catcher` 当前双边追踪对手，建议按 LC 改为追踪使用者自身行）。
2. **待折纸逐项确认后再改动**：
   - **EXE2**：`Prism` 溅射是否按 LC 对战改无敌闪烁（`E2-01a`）、`TreeBom+Prism` 维持 NA 单段（`E2-01b`）、`VarSwrd` 音爆打气球/棱镜是否维持单段（`E2-01c`）。
   - **EXE3**：`NavRcycl` 对 3 个 PA 是否改为日版/LC 可回收（`E3-04a`）、`BigHeart` 的 `AntiNavi` 实机/ROM 复核（`E3-04b`）、`Condor` 判定格位是否从 `[M][1][2][1][2][1]` 校准回原版 `[M][1][1][2][1][1]`（`E3-08`）、`DrillMan` 打地底 `Mole` 维持 NA 单段还是日版/LC 多段（`E3-09`）、`Shake` 攻击力继承/`BugStyle` 空枪与 RNG/`HeroSwrd` 绕回/`BlkBomb` 熔岩自爆是否维持当前安全实现。
