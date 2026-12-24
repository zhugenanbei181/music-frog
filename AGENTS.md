# MusicFrog Agent 总纲

> 层级：L0

## 阅读顺序

先读 [文档地图](docs/README.md)，再读受影响包的 `README.md`、其链接文档与源码。产品说明见 [README](README.md)，使用说明见 [contract 文档](crates/infiltrator-contract/docs/README.md)。

## 强制编码规则（所有 Agent）

多阶段流程一律用显式 `enum`/sealed 状态表达互斥状态，并以 typed transition 和穷尽匹配限定合法迁移。**禁止用多个 `bool`、`Option`/null 或标志位组合藏出隐式状态机；`bool` 只表示真实二值事实。**修改后必须通过 typed-state 质量门禁；细则见 [代码质量底线](docs/CODE_QUALITY_BASELINE.md)。

Core-first 顺序同样是硬门：先完成所有可独立于 UI 推进的底层 Core TODO（domain/contract/ports、application 与 fake/nextest、Mihomo/sing-box adapter 与 conformance、Android owner/IPC/VPNService）。若剩余 Core 收口唯一被现有 UI 消费者的旧调用阻塞，只允许把迁移到新 typed API 的边界接线作为该 Core 切片的一部分一次完成；不改页面布局、视觉或新增 UI 功能。该迁移批次完成后再统一构建/测试 UI，并继续 Core 收口；没有可独立推进的必要 Core 工作后，才进入各 UI 的专属整改。Core 切片用 mock/nextest 验收并提交。

### 架构未决与自底向上逐层裁决铁律（所有 Agent、Core 与 UI 强制执行）

**严禁在架构未决时做上层修修补补！**凡遇到架构没有裁决清楚之处（包括但不限于：所有权 Owner 模糊、领域数据模型缺失、显式状态机未定义、读写与读回契约缺失、跨端语义分歧、生命周期与阶段二义性等），**绝对严禁**在 UI 层（Iced、Bevy、Slint、Android Compose）、Presentation 呈现层或 Host 组装层（Desktop Composition / Android Driver）就地打补丁、加容错旁路、增加临时布尔/状态标志位、自行推导业务事实（如通过本地比对 ID 猜测是否 active），或留下 `// TODO: 待底层支持` 的半吊子实现。

遇到任何架构未决或底层能力缺失，必须**立即暂停上层开发**，回溯到底层按严格顺序逐步裁决并逐层收口，所有 Core、所有 UI 全员遵照执行：
1. **底层先裁决（Domain / Contract / Ports / Owner）**：在权威底层明确唯一所有权（Single Owner）、不可变业务规则、显式 typed 状态机枚举（杜绝隐式标志位组合）、typed 意图命令与权威读回（Readback）契约。
2. **Core 内核与适配层收口（Core Application / Ports / Adapters）**：在 application 与各引擎适配器（Mihomo/sing-box adapter、Android VPNService/IPC）中完成真实业务实现与端口闭环；必须编写单元测试与 Mock/Fake 并在 nextest 中验收通过。
3. **跨端呈现与宿主装配（Presentation / Host Composition）**：在底层稳定后，更新纯呈现投影与宿主依赖注入，不保留私有业务逻辑与中间状态。
4. **上层 UI 消费端接入（UI Surfaces: Iced / Bevy / Slint / Android）**：所有 UI 表面严格作为纯粹的被动消费端接入，仅消费底层已裁决的 typed 快照并向底层发送 typed 意图命令；禁止在 UI 表面沉淀任何第二个业务真源或私有推导逻辑。

**TODO 执行纪律**：执行 `TODO.md` / `todos/` 看板的任何任务时，若发现所依赖的底层架构未决或存在缺陷，严禁为了“办结当前条目”或“让界面先跑通”而在上层做临时修补！必须先建立或认领底层任务，自底向上彻底解决底层后，再推进上层；不能依赖人工审核反复提醒，违者一律视为架构违规打回重做。

### 批次化开发与组团集中验收铁律（高吞吐工程效率法则）

**必须坚持“改动一批一批做、验收一组一组办”，杜绝零敲碎打和盲目大杂烩！**

1. **改动成批推进（Batching by Cohesive Slice）**：
   - 每次开发切片必须限定在同一个清晰边界内：聚焦于同一层级（如纯 Contract 契约组、Core Application 适配组、Presentation 投影组或特定 UI 消费端组），或者围绕一组强耦合的原子条目（通常 ≤5 pt）闭环推进；
   - **严禁跨层随意散布修改**：严禁在一个切片中同时东改底层、西改前端、顺手碰无关模块，导致工作区脏乱、心智上下文分散且无法独立提交与回滚；
   - **原子闭环交付**：同批改动必须在切片内一次性完成新旧入口迁移、旧废弃符号清理与相关单元测试补齐，同次提交。
2. **验收分组分级收口（Grouped Verification Batches）**：
   - **过程期快速定向反馈**：在切片开发过程中，严禁每改动几个文件就盲目执行全量构建或全仓重型测试！只允许运行当前修改包的定向测试（如 `cargo nextest run -p <crate>`）与受影响文件的局部守卫，在数秒内获得反馈，保障极速开发节奏；
   - **产出期组团集中验收**：当过去佛中积攒了同组或同阶段的 `Integrated` 待验证条目时，启动**统一验证批次（Unified Verification Batch）**，一次性跑通全套集成测试、Clippy（`--all-targets -D warnings`）、结构门与契约守卫；
   - **批量解锁与办结**：统一验证批次通过后，**一次性批量解锁并办结一组任务**，在台账中批量登记 archived points。通过集中验收消除重复运行全仓测试的巨大开销，成倍提升工程吞吐量。

## 工作规则

- **分支管理：** `main` 是集成基线。核对旧分支独有提交与未保存改动，验证后归并到 `main`，不得用 reset 或删除分支丢弃工作。从归并后的 `main` 建立 `dev`，持续开发、提交和推送前确认当前分支为 `dev`；不另建临时开发分支或 worktree。
- **版本与发布：** 按 TODO 的目标版本逐条核对任务、验收条件和证据；未满足时继续在 `dev` 开发。达标后从已验收的确切提交 SHA 建立版本分支 `refs/heads/vX.Y.Z`。分支不触发发布，也不等于验收回执。发布前复核产品登记版本、提交和双渠道发布范围，显式区分同名标签 `refs/tags/vX.Y.Z`。推送 `v*` 标签会独立触发 GitHub 正式发布和 crates.io 上架流程，不得用标签试跑；分别核实两条工作流与产物，不以一条成功推断另一条成功。
- **批次收口八问（强制）：** 每次提交批次前必须按 [收口八问](docs/CLOSURE_QUESTIONS.md) 逐条回答并更新状态表；缺项、空答案或证据等级缺失一律视为未收口，禁止提交。只有 `L`/`C`/`D` 证据才能把结论从「部分/缺失」改为「完整」，`scripts/quality/closure-questions-guard.py` 会拒绝不合格的问答。
- **任务真源台账：** 任务真源是 `TODO.md`（看板导航、points 台账）与 `todos/` 看板：`CODE_TODO.md` 现在佛（全部可推未办结工作：待编码/待实现/待补证）、`CODE_TODO_PAST.md` 过去佛（已交付待验证，含单元、集成与实机取证要求）、`CODE_TODO_BLOCKED.md` 斗战胜佛（实现工作依赖外部环境解锁）、`CODE_TODO_FUTURE.md` 未来佛（实现已交付，回执等真实环境）。全仓任务纯粹收敛于此四板，不设体外孤岛看板。开发会话先按 `TODO.md` 看板工作流程的 Agent 执行循环行事：定阶段 → 现在佛按 P0→P1、InProgress→Ready→Planned 选原子条目 → 实现完成同次迁入过去佛（`Integrated`）→ 验证收口通过后办结退出并在台账登记 archived points；看板之间如何流转按该节流转总表执行，不得在旧描述里另记第二份状态。
- **可推性与截图认证双硬门（2026-10-19 起强制）：** 进入现在佛/过去佛的条目必须能指出下一个可在本机执行的动作；只剩真机、tag CI、用户 secrets、上架凭证或异构目标机才能收口的条目整条留在斗战胜佛，不得占用可推看板的注意力。每条业务能力在每个桌面 UI 必须同时具备 contract 锚点、scenario 锚点与 standard/compact 双视口真实像素回执，Android 三 flavor 另需实际交互截图回执；判定入口唯一是 `scripts/parity/resolve_surface_evidence.py` 与 `scripts/parity/visual_receipts.py`，缺任一项只能写「部分」。
- **隐式状态机是质量红线（2026-10-20 起强制）：** 多阶段流程必须是一个 typed enum + typed transition + 穷尽匹配；禁止用多个 `bool`、`Option`/null 或标志位组合藏出阶段表，`bool` 只表示真实二值事实。`scripts/quality/typed-state-guard.py` 是有界词法读器（看不到跨字段的阶段表），因此另有语义审计 `scripts/quality/implicit-state-audit.py` 配合判决台账 `scripts/quality/implicit-state-verdicts.json`：**每个候选都必须有人工判决**（`legitimate` 独立事实 / `fixed` 已改写 / `open` 仍待改），未判决或 `open` 即门禁失败；改写时发现一处改一处，不得攒着。
- **并行工流隔离纪律（2026-10-20 起强制）：** 并行开发必须按**文件所有权**切分，同一文件同一时刻只有一个 owner，跨界修改先与 owner 对齐；**编译不通过的半成品不得放进会被 `cargo nextest --workspace`、`check-structure.sh` 或 capture 构建扫到的路径**（crate 的 `src/`、`tests/`、脚本目录），WIP 先放草稿或 `.evidence/wip/`，收尾时一次性搬入；**开发期验证只跑受影响包**（`cargo nextest run -p <crate>` 与对应 guard），`cargo nextest --workspace` 与全量结构门统一放到收尾批次**只跑一次**，禁止让单个 crate 的 WIP 反复触发全仓重编重挂。
- **同仓多会话的所有权纪律（2026-10-20 起强制）：** 同一仓库可能同时被多个会话操作。**动一个文件前先确认它当前归谁**：以工作树的未提交改动与文件修改时间判断正在被写的文件，**正在被别的会话写的文件一律不碰**（不修、不格式化、不提交）；自己发起的并行流必须把 crate 目录写进派单里的所有权清单，跨界只读不改。需要收尾的半成品宁可留在工作树等对方落地，也不要在对方写到一半时插进去改同一批文件——两个会话改同一文件的结果是双方都丢改动。
- **cargo 并行预算与分组收口（2026-10-20 起强制，仿 ZhuGeTower 的组批节奏）：** 构建资源是全局共享的（本机只有两条 cargo lane），**并行流的 cargo 调用必须错峰**：同一时刻只允许一条流跑 cargo，其余流只写源码与测试、不触发编译；**重构任务按组推进，一组一收口**——同一主题的重构（同一 owner 结构、同一族类型、同一契约面）作为一组同时落地，然后由收口方**统一跑一次**该组的验证（一次 `--workspace` nextest + 一次结构门 + 该组专属 guard），而不是每条改动各跑一遍全仓。禁止出现「多流同时编译 → lane 排队 → 互相等待」；收口顺序：先让各流交付源码，最后由一条流统一构建、统一验证、统一提交。
- **环境故障先归属再动手（2026-10-20 起强制）：** 共享 `/tmp` 配额、cargo lane 争用、合成器起栈失败、真机缺席等外部故障，先判定归属（本切片缺陷 / 他工流 WIP / 纯环境），只修本切片能修的那一类；不得让环境噪声反复打断全仓验证，也不得把环境故障写成代码缺陷。已知缓解：capture 脚本把链接器临时文件放在构建输出旁（`CAPTURE_BUILD_TMP`），共享 `/tmp` 只留合成器 socket 短路径。
- **执行标准（2026-10-20 起强制，所有切片适用）：** ① **底层结构不够就扩 owner 结构**——禁止再塞 `bool`/`Option` 表达阶段或所有权，缺结构就补结构；② **组合优于继承**——跨域行为用组合与显式依赖表达，不用继承层次；③ **该分开的业务分开**——field 归 field、表现归表现、事务归 owner；④ **每个事实只有一个真源**，不留第二份缓存或影子副本；⑤ **非身份改动不碰 wire/快照/语料**，身份改动集中一次做完，不拆成多批半改。判据：每个切片结束时，状态字段应有唯一真源、阶段应有 typed 表达、wire 与快照只随身份变更一次性变更。
- 文档引用遵守单向层级：L0（本文件）→ L1（根 README、TESTING、第三方声明与文档地图）→ L2（跨 crate/surface 公共契约，含共享 UI contract）→ L3（具体 crate、Android、资源和工具实现细则）→ L4（本地 TODO 叶台账）。只允许同级或向下引用，包含 Markdown 链接及正文中的文档路径；实现细则和叶台账不得回引上位契约，公共入口负责向下导航。门禁按文件范围分配层级，校验头部声明与范围一致，并拒绝未登记 Markdown，不能靠改层级声明绕过反向引用检查。
- 新功能先查 [owner 表](docs/FUNCTIONAL_MAP.md)，按 [架构边界](docs/ARCHITECTURE.md) 修改；每项事实只留一个权威来源。遇到架构或契约未决，必须遵循底层先决、自底向上推进，严禁在上层修补绕行。
- 每个新功能切片都先盘点会被新语义取代的旧入口和旧描述；先迁完全部生产消费者，再在同一切片删除旧公开接口、命令、port、DTO、FFI/wire、兼容分支、重复状态表达与过期产品文案。以仓库搜索确认受影响范围内旧符号和旧说法已清零，并以新契约行为测试取代旧路径测试。不得因为旧入口仍能编译、暂时有调用点或“以后再清理”而保留新旧双轨、fallback、重复描述或仅换名入口。只有读取历史持久化格式时可保留旧格式，并且必须由显式版本迁移器隔离。Core 后端的具体约束见 [Core 后端契约](docs/CORE_BACKENDS.md)。
- UI 与平台规则分别见 [共享 UI 契约](crates/infiltrator-contract/docs/README.md)、[Bevy 文档](https://github.com/zhugenanbei181/music-frog/blob/567bdc07f3ef5da1dea1c6d0ffb4a1e6a9a393ee/crates/infiltrator-bevy-ui/docs/README.md) 和 [Android 文档](android/docs/README.md)。**Bevy UI 新代码必须先读并遵守 [Bevy 0.20 UI 能力规范](https://github.com/zhugenanbei181/music-frog/blob/567bdc07f3ef5da1dea1c6d0ffb4a1e6a9a393ee/crates/infiltrator-bevy-ui/docs/BEVY_020_UI_CAPABILITIES.md)**：rem/em 尺寸随 `RemSize` 缩放、`ThemeContext` 两段式主题、官方 headless 控件优先（TabList/Dialog/Popover/Menu）、`FixedNode` 悬浮层、`InlineBox` 行内内容、`bsn_list!`/`Ready`/`despawn_all`。
- 不支持标为 `unsupported`；没有对应证据不写“已验证”。代码规则与验证入口见 [质量底线](docs/CODE_QUALITY_BASELINE.md) 和 [TESTING.md](TESTING.md)。

- **跨表面设计资源强制标准（2026-11-04 起强制）：** 字体、字重、图标与视觉资产必须按 [设计资源强制标准](docs/DESIGN_RESOURCE_STANDARD.md) 落地：`infiltrator_contract::design_resources` 是唯一 typed 权威，`design-authority.json` 是唯一导出真源，`infiltrator_shared::effect_assets::FontFace` 是唯一字体字节 owner，canonical Lucide SVG 是 Tier A 唯一图标源。字重只允许随包物理面 400/500/600，禁止合成假粗、700/Bold、跨 crate 相对字体路径、第二套图标族与未登记的平台分叉；Kotlin/Slint 适配物只能由生成器写入，`design-resource-authority.py` 必须在结构门与 CI 通过。任何身份变化必须有双视口真实像素回执，缺回执只能写「部分」。求同存异以 `PLATFORM_NATIVE_ICONS` 显式理由为准，不得在 UI 层自行推导。
- **跨表面空间利用率强制标准（2026-11-08 起强制，b146 按 FlClash 桌面重裁，b149 按页面形态重定阈值，b203 侧栏上限收归契约导出，b204 用参照物像素重定 `void`，b226 补栈尾比例，b228 按两张真实桌面场景复裁，b233 按窗口高度分档，b244 把外壳自留的底部保留带也纳入比例标准）：** 留白比例上限按 [空间利用率强制标准](docs/SPACE_UTILIZATION_STANDARD.md) 落地：判定入口唯一是 `scripts/parity/space_utilization.py`，测量盒是页身而非窗口，页面底色取自页身左缘 margin 条、绝不用盒内多数色自证。`unused`（尾部地面与内容跨度内部死带的较差者）的上限**按页面形态给定**：帧式列表页 `framed` 4%（卡必须填满页身）、密铺卡片页 `dense` 12%、按内容排布页 `content` 82%（参考产品同形态实测留白 80.6%，一刀切阈值会把参考产品自己判违规）；形态与上限的唯一真源是共享契约 `page_structure` 模块，导出为 `crates/infiltrator-contract/assets/page-structure.json` 供判定器消费，页面与判定器都不得保存第二份数字。**桌面侧栏对标开源 FlClash：侧栏只放导航，选中态是全宽淡底 + 指示条，栈尾空地是合法呼吸位，`pill_tail` 判据已作废**；三项判据是 `chrome_band` 0%（不得混入状态卡/品牌/版本等非导航区块，这些事实只能由标题栏与仪表盘单一真源发布）、`void` **8%**（两张 tracked 桌面图实测行间最大死带 3.06% / 3.49%，短窗口 8 项对 5 项给 2.3x 有界缩放余量）与 `nav_tail_pct` **按窗口高度分档 18% / 50% / 60% / 73%**（同样 y579 的导航栈在 1665px 仪表盘与 1949px 代理页分别留 65.17% / 70.24% 合法尾空，高窗口档取最坏真实场景加 2.76pp 有界余量；短档按已发布 480/780/800px 帧加有界余量收紧）。b203 起上限由契约常量导出，v19 的 `navigation_limits` 三键与 `nav_tail_limits` 高度带是唯一真源；判定器逐帧按真实窗口高度只读导出、缺键或缺档即拒判，`flclash-sidebar-void-guard.py` 必须逐像素复量**全部 tracked 场景**并钉住各自 SHA-256，不得留 Python 私有镜像或只挑一张图。**数据量小不构成豁免，但 `content` 形态按 §3.1 允许止于最后一块**，超标只有三种收口：填满（`CardHeight.page-body` + `ListBody`）、合并同族区块、提升密度并只读 `LumenTheme` 令牌；严禁在 UI 层加布尔开关或私有推导让测量通过。超标帧必须登记 `scripts/quality/space_utilization_debt.json`，`--update-debt` 只允许收紧；两条腿必须随结构门与 CI 通过。**外壳自己占掉的房间同样受约束（b244，§3.6）**：§2 把外壳空气排除在测量盒外是为了不冤枉填满视口的卡，但那条带本身此前无人测量——参照物实测底部保留 39px = 20.00dp，故上限由契约 `page_structure` 一处发布为`shell_air`（实测 20 + 有界余量 8 = 28px，是**长度**不是比例），由 `flclash-shell-reserve-guard.py` 逐像素复量并钉住参照图 SHA-256；横向列宽的比例条款仍归 §3.3，两者不得互相代答。
- 修改 Iced/Bevy 通用组件前，先读 [跨产品共享包契约](docs/SHARED_UI_PACKAGES.md)：
  优先扩展共享 owner，保留必要差异，检查其他消费者和版本兼容性。

## Rust 测试运行器：nextest 唯一（机器门禁）

本机所有带 Rust 的仓库统一执行这条硬约束，**`cargo test` 不得作为测试运行器**。
入口由 `~/.cargo/bin/cargo`（`cargo-gate`）与 `~/.local/bin/cargo` 共同把关，
无论用 PATH 还是绝对路径调用 cargo 都会被拦截；`CARGO_MAKEFLAGS` 等环境变量
不能绕过。测试一律走 `cargo nextest run`（本仓的具体参数见下文/现有章节）。

两个例外是 nextest 自身的实现细节与 nextest 0.9 不支持的能力，不算违规：
- `cargo test --no-run`：nextest list 阶段用它编译测试二进制；
- `cargo test --doc`：doctest 没有 nextest 等价路径。

`cargo check --test` / `cargo build --tests` 只编译测试目标、不执行测试，
但必须显式选包（`-p` / `--package` / `--workspace`）。
机器级实施细则与自检见 `~/.local/share/dev-cpu/rust_budget.py` 与
`~/.local/share/dev-cpu/test_rust_budget.py`。
