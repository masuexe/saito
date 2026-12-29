# EXEPoN 与 EXELoN 接入计划

两作共同立项，按 PoN、LoN 的顺序进入 Canary。以下是开发计划，尚未开放游戏入口。

1. 用两作验证资源识别、ScratchPad 目录读取和 MFi 播放。首个验收目标是两作都能从玩家提供的文件中识别音频资源并在本地试听。
2. 先打通 PoN 构筑、练习和双人对战，再验收回滚、录像与观战。
3. 接入 LoN，单独验证存档、芯片、障碍物和 Trance。两作各自维护字段映射和战斗回归样例。

## 试听两作的音乐

在「设置 → 游戏资源」为 EXEPoN 或 EXELoN 选择对应的 `.sp` 文件，再打开「设置 → 音频 → 音乐库」。每作有独立分页，可试听、收藏或设为菜单音乐。两作可以同时加载。仅试听无需 `.jar` 或 `.jam`。

- 桌面端只记住路径。下次启动时重新读取，移除设置不会删除源文件。使用临时文件选择器的平台仅在本次运行中加载，重启后需要重选。
- 支持带 64 字节 SDK 头和无头的完整 ScratchPad。PoN 的有效载荷为 511,900 字节，LoN 为 512,000 字节。选择错误的游戏或损坏的音频包时保留已加载的曲目。
- 首版收录各自的 10 首循环 BGM，按原始资源编号显示。PoN 的 05 号没有循环标记，因此从 04 跳到 06。短音效、非循环片段和采样播放留待后续接入。
- 内置双算子 FM 音源用于跨平台试听，音色、鼓组与效果器还没有经过具体手机的实录校准。

## 只读检查图像

[doja-compat](../crates/doja-compat/src/lib.rs) 统一识别两作的 ScratchPad，音乐和图像分别校验。游戏内还没有图像浏览入口。开发时可运行以下命令检查本机样本。程序只输出每组的图片数、像素数和含透明色的图片数，不导出素材。

```sh
cargo run --locked -p doja-compat --example doja-images -- "$SAITO_PON_SP"
cargo run --locked -p doja-compat --example doja-images -- "$SAITO_LON_SP"
```

| 游戏 | 第 1 组 | 第 2 组 | 第 3 组 | 共计 |
| --- | ---: | ---: | ---: | ---: |
| EXEPoN | 42 | 16 | 22 | 80 |
| EXELoN | 56 | 14 | 24 | 94 |

`ImageBank::read` 解码 ScratchPad 中的三组静态 GIF。组号对应原始目录项 1–3，组内序号从 0 开始。每张图保留原始像素索引、调色板和透明索引，也可用 `pixels()` 读取 RGBA。日版与英文版按实际目录长度读取。尚未读取 JAR 内的图片。

## 动作与场地

在上述检查命令末尾加 `--frames` 可同时检查帧表和动作引用。下表是日版与英文版样本的检查结果。动作数按各作目录统计，PoN 取玩家动作，LoN 的目录还包括特效。

| 游戏 | 图表 | 裁切区域 | 序列 | 序列总步数 | 动作 | 循环动作 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| EXEPoN | 56 | 903 | 254 | 1,657 | 22 | 1 |
| EXELoN | 70 | 日版 1,155，英文版 1,156 | 712 | 10,025 | 331 | 45 |

[动画模块](../crates/doja-compat/src/animation.rs)从第 0 项读取帧表，按游戏分别读取动作数据。PoN 处理等待和区间重复，LoN 按顺序叠加最多四层，最短的一层结束时动作结束。`AnimationBank::pose` 使用从 0 开始的更新次数。空白帧仍占一次更新，非循环动作到期后由调用方选择下一个动作。

`Surface` 可以在 240 × 240 的 RGBA 缓冲区上绘制 6 列 3 行的静态场地和指定动作。当前使用图片原始调色板，场地底色由调用方提供。暂时跳过 LoN 的 1 × 1 占位图，尚未接入形态替换、动态换色、背景与 HUD。像素测试使用自制图，实际战斗画面待实机对照。详见[帧表与坐标记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/sprite-tables.md)。

## PoN 单人动作检查

[动作驱动](../crates/doja-compat/src/pon.rs)按战斗更新次数推进，输入和输出都不依赖渲染帧率。开发时可用下列命令在终端检查一次向右移动、松键开火和普通受击。命令只读取本地样本，输出逐次状态，无需加载存档或启动游戏。

```sh
cargo run --locked -p doja-compat --example pon-trace -- "$SAITO_PON_SP" 'RB . . . ! .'
```

每个空格分隔的输入占一次更新。`L U R D` 表示按下一次方向键，`B` 表示本次按住射击，省略即松开。`!` 模拟一次已接触的普通非致命攻击，`.` 表示本次没有按键或攻击。上例从第 0 次更新开始，第 1 次落到 (2,1)，第 2 次开火，第 3 次站立，第 4 次受击。

- 移动在出发和落地时各检查一次。即使第一次受阻，下一次仍会检查。场地按归属、空洞和占用情况限制移动，支持离开裂地板时破洞和冰面续滑。
- 普通与蓄力射击从 ScratchPad 第 23、24 项读取动作和开火延迟。默认蓄力等级为 1，按住 38 次更新后松开发出蓄力射击。开火事件和动作结束分别计时。
- 普通受击会打断移动和已开始的攻击前摇。移动中预约、尚未开始的攻击会保留，恢复后自动执行。把命中当次记为 0，第 17 次恢复站立，第 18 次可接收新方向，第 30 次可再次受击。

这条命令只检查默认形态的动作时序，受击由测试输入触发。参见[动作时序及 JVM 对照记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/pon-player-updates.md)。

## PoN 双人判定

[双人模拟](../crates/doja-compat/src/pon/battle.rs)接收每次更新的两份输入，记录开火、命中、HP 和胜负。普通炮和蓄力炮在开火后一次更新命中，伤害分别为攻击等级的 1 倍和 10 倍，均无硬直。加农炮系列从使用当次算第 0 次，第 4 次开火，第 7 次命中，基础伤害为 40、80、120。伤害和时序从本机资源读取。详见[原版对照](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/pon-shot-contacts.md)。

Saito 的双人规则先移动双方，再按发射时的行和命中时的目标格判定。直线射击能越过洞，遇到阻挡物会停止。双方在同一次结算中 HP 都归零时保留双方伤害，按 [EXE5 双机实测](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/exe5/rom-map.md#L1140)和 [EXE6 存活检查顺序](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/exe6/engine/battle-flow.md#L548-L557)先判槽位 0 淘汰，槽位 1 获胜。槽位按对战顺序固定，与本机视角无关。默认不启用英文版的普通炮百倍伤害选项。当前接口接收预选的加农炮系列队列，尚未开放练习和联机入口。

## 音乐与机型差异

首版默认使用玩家导入版本的 MFi/MLD 数据和统一的内置 FM 音源。音乐库与对战共用播放设置。音源选择只影响本机听感，不参与联机握手、战斗状态校验或录像判定。

| 观察到的差异 | 处理方式 |
| --- | --- |
| 同一游戏的不同资源包里，同一曲目的音符、时值或编排不同 | 跟随导入版本。重新加载文件时替换该作的音序，不缓存合成后的音频。 |
| 序列一致，实机音色、鼓组或同时发声数不同 | 由音源配置处理。首版提供统一默认值，实机对照后再增加机型预设。 |
| 同一份数据出现错八度、漏音或变调异常 | 先核对事件解析、弯音、声部限制和采样触发。保留原始数据，记录可复现的机型与版本组合。 |

对照时先确认游戏实际选中了哪份资源。文件摘要不同只能说明字节有差异，还要比较解码后的事件。若事件一致，再用同一段输入对比不同设备的播放结果。目前对照的每作日版与英文版样本中，解压后的音频包逐字节相同。尚未核实两作是否存在按机型分发的不同编曲。

## 验证

在仓库根目录运行以下命令。后续样本测试需要将 `SAITO_PON_SP` 和 `SAITO_LON_SP` 分别指向本地的测试样本副本。它们只在测试时生效。

```sh
cargo test --locked -p doja-compat --all-targets
cargo test --locked -p saito-audio --lib mfi
cargo test --locked -p doja-compat --tests -- --ignored
cargo test --locked -p saito-audio --lib mfi::tests::scratchpads -- --ignored
cargo test --locked -p saito --lib doja_music_library -- --ignored
# Linux 图形会话中，使用临时数据目录验证导入、分页、试听和收藏
SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib doja_settings_preview -- --ignored
```

## 后续对照

- 用自制短测试序列分别检查旋律与打击乐、八度、弯音、复音、采样触发及循环边界。仓库只保留自制样例和检查结果。
- 在桌面和移动端对同一输入核对事件时间线，检查默认音源的音高、节奏、漏音和循环衔接。
- 记录实机型号、游戏版本、资源摘要和对照结果。有实机依据后再使用具体机型名称。自选 SF2 音色库可作为后续独立选项。

参考[两作资源格式记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/formats-and-protocol.md)和[战斗机制差异](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/pon-vs-lon-bytecode.md)。
