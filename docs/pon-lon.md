# EXEPoN 与 EXELoN 接入计划

两作的首版对战入口仅在原生 Canary 或编译时设置了 `SAITO_ENABLE_PON=1` 的开发版中可见。两作共用这个开关。LoN 以日版 1.00.01 为验证基准。

1. 用两作验证资源识别、ScratchPad 目录读取和 MFi 播放。首个验收目标是两作都能从玩家提供的文件中识别音频资源并在本地试听。
2. 先打通 PoN 构筑、练习和双人对战，再验收回滚、录像与观战。
3. 接入 LoN，单独验证存档、芯片、障碍物和 Trance。两作各自维护字段映射和战斗回归样例。

## 在 Saito 玩 PoN 和 LoN

桌面版可在启动前设置 `SAITO_PON_SP` 和 `SAITO_LON_SP`，分别指向两作的 `.sp` 文件。也可以只设置 `SAITO_JAR_ROMS`，目录里应有 `PoN/sp/PoN.sp` 或 `LoN/sp/LoN.sp`。最后会在 `SAITO_ROMS` 的各个目录里按相同结构查找。启动后可在「游戏资源」查看环境变量和加载状态。手动选择的文件优先，移除手动设置会重新读取环境变量。环境路径不写入玩家配置。

```sh
# 已配置上述任一种路径时，可直接进入游戏，无需打开文件选择器。
SAITO_ENABLE_PON=1 cargo run --locked -p saito --bin saito
```

1. 未配置环境变量时，打开「设置 → 游戏资源」，选择对应作品的 `.sp` 文件。在主菜单的外传分组选择 EXEPoN 或 EXELoN。练习和联机都使用本机文件，无需导入原作存档。
2. 在「对战」页选择、新建、复制或删除构筑。两作分别保存构筑列表，原有的单份构筑会作为第一项显示。按 Ctrl+F 搜索名称。选择「编辑」后可点击标题改名。旧数据无法读取时会提示使用初始构筑，保存时会另建一项。

   - **领航员**　调整 HP 和攻击等级，查看常驻芯片及文件夹用量。点预览中的槽位可直接跳到文件夹的对应位置。点「练习」可试用当前草稿，离开练习后回到编辑页，未保存的修改和撤销记录都会保留。
   - **文件夹**　沿用正作的文件夹和芯片库。选中槽位后按 R 设置或取消常驻芯片，按 Del 移除芯片。在芯片库按 Ctrl+F 搜索，可多选分类、切换排序方式和方向。开启「合并编码」后，用左右方向键选编码，再确认换入。从芯片库返回会先回到原槽位。
   - **个人化装置**　左侧 3 列 × 4 行共 12 格，右侧列表显示单份占用与已装数量。单击查看说明。双击未装的程序可装入一份，双击已装程序或左侧占用格可移除一份。从列表拖到技能槽可再装一份，拖回列表可移除抓住的那一份。槽位自动排列，拖到两区之外松开即可取消。手机上先长按再拖动，上下滑动仍可浏览列表。也可以使用底部按钮移除或再装一份。练习入口在「领航员」页。装备和换卡共用撤销记录。卸下扩容程序会导致文件夹超限时，请先换掉多出的芯片。

   按 Ctrl+Z 撤销、Ctrl+Y 重做。编辑时可以暂留空槽，装满 30 张且符合规则后才能练习或保存。按 Ctrl+S 或「保存」写入 Saito 设置，退出编辑会放弃未保存的修改。

3. 「练习」直接开始，初始对手是使用相同构筑的 CPU。「练习设置」可以选择对手构筑、CPU 或固定靶、半速／正常／倍速，以及本机该作可循环的 BGM。设置在离开对战页时重置。练习速度不影响联机与录像的时间轴。
4. 选牌和对战沿用 GBA 键位。方向键移动光标，A 选中，B 撤销，Start 跳到 OK，再按 A 确认。可以组合相同编号或相同代码的芯片，星号代码可通配，一次最多五张。PoN 的 ADD 消耗所选芯片来增加下轮手牌上限，最多十张。LoN 的 TRANCE 和 SHUFFLE 见下文。未选择芯片也可以按 OK。
5. 对战时按 A 使用芯片，按住 B 蓄力，松开射击。CUSTOM 满后任一方按 L 或 R，双方回到选牌阶段。正常更新间隔为 62 毫秒。左右方向使用固定场地坐标。战斗中按 Start 或 Esc 打开对战菜单。练习会暂停，可重新开始。联机继续推进，菜单打开期间不发送操作。
6. 选择「创建房间」后可以复制房间码，切换公开、仅凭房间码、关闭观战，或设置观战延迟。沿用 Saito 记住的可见性，未设置时默认为公开。公开房间显示作品和房主昵称。房主为 1P，客机为 2P。
7. 打开「房间列表」，可以筛选当前作品、加入空位或中途观战。选择其他作品的公开房间会检查本机资源并切换作品，退出跨作品观战时返回原作品。未公开的房间请先切到对应作品，再输入房间码。
8. 观战底栏显示直播或防窥延迟、追帧、缓冲和重连状态。「设置」可以隐藏 HP 和 CUSTOM 计量条，选择显示 1P 或 2P 的下一张芯片，也可关闭芯片提示。设置只对自己生效，同一房间再战时保留。打开设置不暂停比赛，观众不能操作比赛、调速或跳转。
9. 观众看完结算后可点「保存录像」。双方立即再战时，点「保存上局」可保存紧邻的上一局。没播完就切局时没有这个入口。保存失败可以重试，离开房间或房主禁用观战时清除未保存的录像。
10. 练习和联机玩家正常结算后会自动保存录像。PoN 和 LoN 的录像扩展名分别为 `.saitoponreplay`、`.saitolonreplay`。在「录像」页可按文件名搜索、预览、播放或删除录像。回放可暂停或前后跳转。主菜单优先展示近期兼容录像。未结束的对局不写入录像。单个文件最多记录 120,000 次更新，超限会提示保存失败。

键盘默认用 Z、X 对应 A、B，用 A、S 对应 L、R，Enter 对应 Start。键盘和手柄改键沿用 Saito 的 GBA 设置。若将鼠标左键或右键绑定到战斗动作，需在战斗画面内按下，面板仍可正常点击。

### 个人化装置

领航员页的 HP 和 ATK 按钮调整基础值，下方显示装备后的实战数值。构筑列表、草稿练习、联机、观战和录像使用同一套结算。对战不读取剧情库存，可在容量允许时重复安装。数值加成可叠加，护盾等开关效果只生效一次。两作分别从本机资源读取占用和 HP 加成，详见[程序表与战斗规则](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/navicust.md)。

- 两作均支持扩充手牌和 Mega、Giga 限额，提升攻击、蓄力和 HP，以及开局屏障、超级装甲、空中鞋、紧身衣和组合程序。彩斗徽章（サイトバッチ）先将基础 HP 减半，再结算 HP 加成。
- PoN 首轮装备 Second Chance 时，可在未选芯片的情况下按一次 ADD 重抽。常规 ADD 仍需要选牌。LoN 可装备浮空鞋和变身延长程序。
- 标为「仅查看」的程序不能装入。剧情、战后恢复和 PoN 的属性徽章暂不参与对战。当前 PoN 按普通无属性形态结算，未模拟程序属性配比和属性蓄力炮。

没有安装程序的构筑仍按旧格式保存。新版可读取旧构筑和规则匹配的旧录像。带装备的构筑和新版录像需要新版客户端。PoN 和 LoN 的对战和观战双方需使用相同的对战协议版本及兼容的程序数据。信令服务无需更新。

### PoN 兼容范围

这是 Saito 的双人对战规则。当前使用普通形态、标准场地、30 张芯片、5 张 Mega 和 1 张 Giga 的基础限额。基础 HP 上限为 1,000，攻击等级 1–5。首版编辑器开放常驻容量到 99 MB。默认文件夹由 Saito 配置。导入失败或新资源不兼容时不会改写已有构筑。重新选择可用资源即可再试。

[目录](../crates/doja-compat/src/pon/folder.rs)可读 179 种芯片、507 个编号与代码组合。[选牌](../crates/doja-compat/src/pon/session.rs)按原始表查找 34 条程序进阶配方。编辑器只列出已有命中或回复判定的 35 种芯片和 9 种进阶效果，包括加农炮系列、部分直线射击、剑和回复。遇到尚未支持的进阶时可撤销重选。特殊场地效果、召唤、时间停止、全芯片行为、剧情和原版存档导入均不在当前支持范围。详见[文件夹与判定记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/pon-folders.md)。

[回滚](../crates/saito/src/pon_net.rs)使用 Saito 的 RTC、输入传输和 getgud。握手比对战斗规则指纹，双方先提交构筑及随机数的摘要，再交换内容生成洗牌种子。握手不包含本机文件、芯片名称、图像或音乐。预测只延续按住射击的状态。胜负须经双方确认，录像和观战只接收按 1P、2P 排列的已确认输入。回放需要兼容的本机规则。日版、英文版样本可互通。

## LoN 日版芯片与战斗数据

[LoN 读取模块](../crates/doja-compat/src/lon.rs)支持日版 1.00.01 的 ScratchPad。下面的命令可在本地检查战斗数据，只需 `.sp`，不读取玩家存档。

```sh
# 查看目录统计。末尾加内部编号可查看一条记录。
cargo run --locked -p doja-compat --example lon-catalog -- "$SAITO_LON_SP"
cargo run --locked -p doja-compat --example lon-catalog -- "$SAITO_LON_SP" 2
```

- 可入文件夹的芯片共 226 种，含 164 种 Standard、56 种 Mega、6 种 Giga，共 583 个编号与代码组合。内部编号 0、1 是普通炮和蓄力炮，2 对应图鉴 001 加农炮。读取的威力为基础值，尚未应用 SP 芯片的存档加成。
- 41 条程序进阶配方对应 35 个结果。结果编号最高为 262，不能按单字节保存。前三个结果也有 Giga 标记，文件夹目录只收录代码表里可用的芯片。
- 367 条攻击记录关联 325 组判定参数和 185 条轨迹。加农炮使用动作 7，延迟 4 次更新，动作时长 8 次更新。这里的延迟指发射时机，命中时间还要结合后续碰撞判定计算。

已用本机日版 JAR 逐项核对数值字段。详见[日版战斗表与验证方法](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/lon-battle-tables.md)。对战使用 Saito 的 Rust 规则，按本地数据计算行动时长、出招延迟和威力。两作各自保存构筑，分开列出录像。握手、观战和回放都会检查规则指纹，LoN 使用单独的标记，PoN 保留原来的指纹、录像头和结算格式。

### LoN 选牌与变身

1. 练习或联机均可使用六种形态，每种每局一次。普通形态下，尚未选牌且手里有可用的属性芯片时，按 GBA **R**（默认 S）或点 **TRANCE**。选择标有 ◆ 的芯片，按 B 可撤销。芯片上的名称表示可变成的形态。
2. 第一张用来变身，占一个选牌位，不参与后续代码匹配或程序进阶。可再选择最多四张，然后按 Start 跳到 OK，用 A 确认。双方确定后才开始演出。变身默认持续三轮，装备程序后最多五轮，变身和解除期间暂停战斗与 CUSTOM 计时。
3. 变身后，状态栏显示形态和剩余轮数。按住 B 再松开发动该形态的蓄力攻击。Flame 下一轮手牌上限增加一张，最多八张，仍最多选五张。Search 可用 **SHUFFLE** 重抽未选的芯片，三次额度在形态持续期间共用。
4. 石块芯片在正前方放置一个 200 HP 的障碍物，每方同时最多两个。空洞、已有角色、预约移动目的格和已有障碍物的位置不能放置。石块会阻挡移动和直线射击，被打碎或到期后腾出格子。

### LoN 兼容范围

- 编辑器开放已有基础判定的 47 种芯片和 10 种进阶效果，涵盖加农炮、连射、部分属性射击、剑、回复和石块。可以查到的全部 226 种芯片中，其余芯片暂时不能编入对战文件夹。未实现的进阶可以撤销重选。
- 首版以对战可玩和确定性回放为目标。部分追踪、范围攻击、蓄力技按简化射程结算。未覆盖全部异常状态、场地连锁、召唤、时停、技能和音效。变身使用本机调色板，演出保留合体、白闪和解除时序。详见[日版动作与选牌对照](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/lon-player-updates.md)。
- `lon::SavedFolder::read` 按原作 Save(0) 的编号与代码索引只读解析四个文件夹和前三个常驻槽位，测试使用合成数据。游戏不会自动导入原作存档，也不会改写 `.sp`。对战不依赖剧情进度、解锁标记或 SP 击破时间。

## 日版 JAR 重编译评估

两作可以共用字节码翻译器和 DoJa 运行时。建议先用重编译结果核对战斗行为，保留现有的 `.sp` 导入方式。Saito 目前用 Rust 执行两作战斗，运行时不加载 JAR。

在 Linux 上用 [rmexe-mobile-recomp 837a1a7](https://github.com/masuexe/rmexe-mobile-recomp/tree/837a1a75db895fb97f9fb050f65f5a08cea7876a) 的干净源码验证。分别把本机日版 `.jar` 和 `.sp` 的副本放在该项目 `assets/PoN_jp/{bin,sp}` 和 `assets/LoN_jp/{bin,sp}` 下，不提供 `.jam`。用 CMake 构建 `pon_jp_recomp`、`lon_jp_recomp`，分别运行 `--pvp-self-test`，存档和配置指向临时目录。两作均通过。PoN 覆盖 213 个技能编号、50 次多帧回滚，LoN 通过 A–Q 组自测。以上结果只覆盖独立重编译项目。

### 接入边界

- **战斗行为**。翻译器生成 C++，另由两作各自的对战代码调度双人输入和结算。两者都将同时倒下判为平局。Saito 保留 GBA 键位、固定槽位和同帧双倒判 2P 胜的约定。
- **回滚与录像**。生成的静态字段、堆、随机数和对战状态需要随对局单独保存和恢复。先用同进程两局交错推进验证隔离，再用同一组输入核对逐帧状态、回滚重演和录像回放。若判定发生变化，需区分联机和录像的规则版本。
- **分发**。当前工具在构建时读取玩家的 JAR，生成的源码和二进制只用于本地验证。正式接入前还需验证从本机 JAR 导入战斗逻辑的方案，避免要求玩家安装 C++ 编译器或把游戏程序打进 Saito。

### Rust 受击判定原型

[原型](../crates/doja-compat/src/pon/jar.rs)只编入测试。要复现，设置 `SAITO_PON_JAR` 和 `SAITO_PON_SP` 分别指向日版 1.00.00 的 JAR 和 ScratchPad，然后运行以下命令。无需安装 Java。

```sh
cargo test --locked -p doja-compat --lib pon::jar -- --include-ignored
```

测试核对 `app/Rock.class` 的摘要，把 `MoveSet`、`Hit`、`AniSet` 和 `Syoumetu` 转成内存中的指令，再由 Rust 执行。攻击参数和动作表取自本机 ScratchPad。12 组受击结果与独立 JVM 对照一致。另一项测试让 getgud 错误预测一次致死攻击，回退四步，逐次比较双方的完整快照。测试输入从命中时开始，尚未执行移动、碰撞和整场对战。需要额外对象的路径（例如护盾破裂）会报错并丢弃本次写入。

## 试听两作的音乐

在「设置 → 游戏资源」为 EXEPoN 或 EXELoN 选择对应的 `.sp` 文件，再打开「设置 → 音频 → 音乐库」。每作有独立分页，可试听、收藏或设为菜单音乐。两作可以同时加载。仅试听无需 `.jar` 或 `.jam`。

- 桌面端只记住路径。下次启动时重新读取，移除设置不会删除源文件。使用临时文件选择器的平台仅在本次运行中加载，重启后需要重选。
- 支持带 64 字节 SDK 头和无头的完整 ScratchPad。PoN 的有效载荷为 511,900 字节，LoN 为 512,000 字节。选择错误的游戏或损坏的音频包时保留已加载的曲目。
- PoN 收录 BGM 00 至 10，LoN 收录 BGM 00 至 09，按原始资源编号显示。PoN 的 BGM 05 标为「仅试听」，播完自动停止，不能收藏或设为背景音乐。其余 20 首可循环播放。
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

`Surface` 可以在 240 × 240 的 RGBA 缓冲区上绘制 6 列 3 行的静态场地和指定动作。LoN 可按形态替换角色调色板，其余使用图片原始调色板，场地底色由调用方提供。暂时跳过 LoN 的 1 × 1 占位图。PoN 由 Saito 绘制 HUD，尚未接入形态替换和动态换色。像素测试使用自制图，实际战斗画面待实机对照。详见[帧表与坐标记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/notes/sprite-tables.md)。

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

Saito 的双人规则先移动双方，再按发射时的行和命中时的目标格判定。直线射击能越过洞，遇到阻挡物会停止。双方在同一次结算中 HP 都归零时保留双方伤害，按 [EXE5 双机实测](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/exe5/rom-map.md#L1140)和 [EXE6 存活检查顺序](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/exe6/engine/battle-flow.md#L548-L557)先判槽位 0 淘汰，槽位 1 获胜。槽位按对战顺序固定，与本机视角无关。默认不启用英文版的普通炮百倍伤害选项。

## 音乐与机型差异

首版默认使用玩家导入版本的 MFi/MLD 数据和统一的内置 FM 音源。音乐库与对战共用播放设置。音源选择只影响本机听感，不参与联机握手、战斗状态校验或录像判定。

| 观察到的差异 | 处理方式 |
| --- | --- |
| 同一游戏的不同资源包里，同一曲目的音符、时值或编排不同 | 跟随导入版本。重新加载文件时替换该作的音序，不缓存合成后的音频。 |
| 序列一致，实机音色、鼓组或同时发声数不同 | 由音源配置处理。首版提供统一默认值，实机对照后再增加机型预设。 |
| 同一份数据出现错八度、漏音或变调异常 | 先核对事件解析、弯音、声部限制和采样触发。保留原始数据，记录可复现的机型与版本组合。 |

对照时先确认游戏实际选中了哪份资源。文件摘要不同只能说明字节有差异，还要比较解码后的事件。若事件一致，再用同一段输入对比不同设备的播放结果。目前对照的每作日版与英文版样本中，解压后的音频包逐字节相同。尚未核实两作是否存在按机型分发的不同编曲。

## 验证

在仓库根目录运行以下命令。后续样本测试需要将 `SAITO_PON_SP` 和 `SAITO_LON_SP` 分别指向本地的测试样本副本。桌面应用也会使用这两个变量。

```sh
cargo test --locked -p doja-compat --all-targets
cargo test --locked -p doja-compat --test lon -- --include-ignored
cargo test --locked -p saito-audio --lib mfi
cargo test --locked -p doja-compat --tests -- --ignored --skip pon::jar
cargo test --locked -p saito-audio --lib mfi::tests::scratchpads -- --ignored
cargo test --locked -p saito --lib doja_music_library -- --ignored
# Linux 图形会话中，使用临时数据目录验证导入、分页、试听和收藏
SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib doja_settings_preview -- --ignored
```

原生开发版可额外设置 `SAITO_PON_ALT_SP` 指向另一语言的样本。回环测试使用进程内信令服务、两个本地 RTC 端点和中途加入的观众，核对公开房间发现、切换为仅凭房间码、双倒结算及录像。窗口测试需在 Linux 图形会话中单独执行。两份资源都可用时，LoN 窗口测试还会从列表进入 PoN 房间观战并返回。测试前取消外部信令服务器覆盖，让窗口连接本地测试服务。

```sh
export SAITO_ENABLE_PON=1
cargo test --locked -p saito --lib pon_net -- --include-ignored
cargo test --locked -p saito --lib pon_recording -- --ignored
cargo test --locked -p saito --lib pon_invite_watch -- --ignored
cargo test --locked -p saito --lib lon_recording -- --ignored
cargo test --locked -p saito --lib lon_invite_watch -- --ignored
env -u SAITO_SIGNAL -u SAITO_REPLAYS SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib pon_watch_in_window -- --ignored
env -u SAITO_SIGNAL -u SAITO_REPLAYS SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib lon_watch_in_window -- --ignored
env -u SAITO_SIGNAL SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib lon_window_workflow -- --ignored
SAITO_DATA="$(mktemp -d)" cargo test --locked -p saito --lib pon_window_workflow -- --ignored
```

## 后续对照

- 用自制短测试序列分别检查旋律与打击乐、八度、弯音、复音、采样触发及循环边界。仓库只保留自制样例和检查结果。
- 在桌面和移动端对同一输入核对事件时间线，检查默认音源的音高、节奏、漏音和循环衔接。
- 记录实机型号、游戏版本、资源摘要和对照结果。有实机依据后再使用具体机型名称。自选 SF2 音色库可作为后续独立选项。

参考[两作资源格式记录](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/formats-and-protocol.md)和[战斗机制差异](https://github.com/masuexe/rockmanexe-reverse/blob/main/docs/mobile/pon-vs-lon-bytecode.md)。
