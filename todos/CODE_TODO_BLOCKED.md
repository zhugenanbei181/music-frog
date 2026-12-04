# MusicFrog 工程 TODO · 斗战胜佛（环境阻塞待解锁）

> 层级：L4

## 0. 编写规则

- 本板只放**当前环境无法推进**的未办结条目：剩余闭环动作必须依赖仓库之外、且此刻不存在的外部环境（ARM64 物理设备、受控 tag CI runner、用户 secrets/持久 keystore、crates.io 上架凭证、异构目标机与被禁平台 target）。
- **执行标准（2026-10-20 起强制）：** 底层结构不够就扩 owner 结构，禁止再塞 `bool`/`Option`；组合优于继承；field 归 field、表现归表现、事务归 owner；每个事实只有一个真源，不留第二份缓存；非身份改动不碰 wire/快照/语料，身份改动集中一次做完。
- **可推条目禁止留在本板**：只要条目还剩至少一个可在本机执行的动作（统一 nextest/clippy/guard 批次、本地 Gradle 与模拟器 M1、本地真实引擎二进制 smoke、`cargo package`/dry-run、纯代码实现），它就属于[现在佛](CODE_TODO.md)或[过去佛](CODE_TODO_PAST.md)，本板不得预占。判定以「条目的下一个可执行动作」为准，不以条目是否已实现为准。
- 每条必须写明三件事：**阻塞方**（谁/什么提供环境）、**解锁条件**（拿到什么证据即可办结）、**本板停留期间的可执行动作**（若有任何本机动作，说明它为何不构成办结）。
- 状态固定 `Blocked`。本板条目不计入执行态进度，不阻塞其它板条的选取与统一验证批次。
- 环境到位后，同次把条目迁回[过去佛](CODE_TODO_PAST.md)（已交付待验证）或[现在佛](CODE_TODO.md)（仍需实现），并在 §六 登记迁出记录；办结后按[台账](../TODO.md)登记 archived points。
- 外部环境只是条目的**子条件**时不必拆条：条目本体留在可推的看板，其阻塞腿在本板 §五 交叉索引里登记，避免同一事实两处登记。
- 本板不重复记录已经在过去佛/未来佛登记的条目正文；迁入时必须整条迁入（含 ID、owner、points、依赖、验收、当前证据），不得只留摘要。
- **并行工流与验证纪律（2026-10-20 起强制）：** 并行开发按文件所有权切分，编译不通过的半成品不得放进会被 `cargo nextest --workspace`、结构门或 capture 构建扫到的路径（WIP 先放草稿或 `.evidence/wip/`）；开发期只跑受影响包，全仓 `cargo nextest --workspace` 与全量结构门统一放到收尾批次只跑一次；共享 `/tmp` 配额、cargo lane 争用与合成器起栈失败等外部故障先判定归属，只修本切片能修的那一类。

## 一、ARM64 真机取证（无物理设备，11 条 / 36 pt）

- [ ] PARITY-001.6 [kind: evidence] [priority: P0] [points: 5] [owner: infiltrator-slint + infiltrator-bevy-ui + infiltrator-iced + scripts/android] [status: Blocked] 四表面四主题当前构建像素回执与 FlClash 同场景复核 —— 桌面 192 张主题实图已于第九十三批次闭环交付；余 Android 36 张实机截图外部设备腿 [release: 0.70] [surface: mixed] [class: evidence]
  - 产物：三桌面 16 页 × 4 themes standard 视口及 Android Compose 三 flavor 核心页四主题图，均绑定当前 binary/source/build、PNG SHA、视口与 theme marker；附逐页并排差距索引。
  - 验收：桌面 192/192、Android 36/36 回执由 `visual_receipts.py` 绑定本轮构建并通过主题/像素/几何验证；逐页评审表覆盖率 100%。
  - 当前证据（L）：第九十三批次桌面三端（Iced / Bevy / Slint）192 张主题实图已完成真机重采入库并刷新 manifests；`screenshot-identity-guard --mode enforce` 扫描 550 张截图 10 处白名单别名 0 违规；`bevy_rem_guard` 与 `bevy_scene_gate` 0 违规；`check-structure.sh` 全量结构门 exit 0；nextest 553/553 全绿。
  - 阻塞方：ARM64 Android 物理设备 / 模拟器（当前无可用环境提取 Android 36 张实机截图）。
  - 解锁条件：真机或受控 CI 上运行 `scripts/android-device-evidence.sh` 产出 36 张真实交互回执并验签入库；取得后同次迁回过去佛走统一批次办结。
  - 本板停留期间：桌面端 192 张截图与契约/消费腿已闭环，无剩余本机可执行动作。
- [ ] BANDROID-041.3.2R.15 [kind: mechanism] [priority: P1] [points: 5] [owner: protocol contract + presentation + Application] [status: Blocked] Protocol editor model split from persistence use case [release: 0.70] [surface: android] [class: feature]
  - 产物：Protocol form/draft/preview projection 归 presentation；Profile 写入继续由 Application use case 接收 typed intent，UI 不直接调用持久化方法。
  - 依赖：BANDROID-041.3.2R.13、.14.1～.14.7；ProfileDocument codec contract；Core-first 阶段门。
  - 验收：旧 Application protocol-form presentation exports 与 UI imports 清零；编码 round-trip、拒绝/取消/保存终态由 fake/nextest 覆盖。
  - 当前证据：`5a7db497-6576-436c-a437-b73695098f8b`；790 passed；5116/5116。
  - 阻塞方：ARM64 Android 物理设备（当前无设备；x86_64 模拟器不能替代 ARM64 腿）。
  - 解锁条件：真机上完成协议编辑表单实际运行取证并回填证据身份；取得后同次迁回过去佛走统一批次办结。
  - 本板停留期间：实现与本地证据已闭环，无剩余本机可执行动作。
- [ ] CORE-007.2 [kind: mechanism] [priority: P0] [points: 2] [owner: infiltrator-android IPC adapter + :vpn owner] [status: Blocked] Android 消费者 scope fence 与 Binder readback/adopt [release: 0.70] [surface: android] [class: feature]
  - 产物：Binder death/rebind 后先 readback/adopt Core 与 VPN 双状态再接命令；过期 generation/session 回执不改写新 owner 状态。
  - 依赖：BANDROID-040.2/040.4 typed IPC；BANDROID-040.5 同窗回归。
  - 验收：Rust fake bridge 与 Kotlin fake transport 覆盖双 readback 顺序、Unavailable/stale 无副作用；nextest 与 Core host JVM 批次通过。
  - 当前证据：`f9d6be76-6996-495b-9b78-b5181ef1046a`；3100 passed；5116 passed；13/13。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：真机 Binder death/rebind 设备取证回执；取得后同次迁回过去佛。
  - 本板停留期间：fake/nextest/JVM 批次已闭环，无剩余本机可执行动作。
- [ ] BANDROID-041.3.3 [kind: mechanism] [priority: P1] [points: 2] [owner: android/bevy-host driver] [status: Blocked] Android Bevy product dependency closure [release: 0.70] [surface: android] [class: feature]
  - 产物：driver 仅装配 NativeActivity、typed `AndroidOwnerClient`、Bevy UI/widgets/contract 与 system-host ports/Insets/IME adapter；capture-only Application 路径排除。
  - 依赖：BANDROID-041.3.2A、.3.2R.13、.14.1～.14.7、.15。
  - 验收：移除 `ui-application-projections`；locked Android target tree 无 application/composition/mihomo-api/platform；UI package nextest 留 CORE-UI-002。
  - 当前证据：`d357a7f7-c103-4a0f-bec1-01ccb9a9a518`；795 passed；5116/5116；6/6。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：最终 driver `.so`/APK 的 ELF 设备验证回执；取得后同次迁回过去佛。
  - 本板停留期间：依赖闭包与本地批次已闭环，无剩余本机可执行动作。
- [ ] BANDROID-002.4 [kind: mechanism] [priority: P0] [points: 2] [owner: Android MihomoVpnService] [status: Blocked] VPN lifecycle bounded WakeLock [release: 0.70] [surface: android] [class: feature]
  - 产物：仅在 Start/Cleanup transaction 持有有时限 partial WakeLock；typed lease 绑定 generation/deadline，终态及时释放，系统 timeout 作兜底，空闲期不持有。
  - 依赖：BANDROID-002.1 VPN lifecycle admission。
  - 验收：fake handle 覆盖 acquire/join/expiry/release failure/stale generation；host integration 确认 Start 与 Stop/Revoke task 的 finally 收口；Manifest 声明由 contract guard 覆盖。
  - 当前证据：178/178；11/11。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：最终 APK 安装与真机功耗样本回执；取得后同次迁回过去佛。
  - 本板停留期间：fake 与 host integration 批次已闭环，无剩余本机可执行动作。
- [ ] BANDROID-005.1 [kind: mechanism] [priority: P0] [points: 3] [owner: Android 原生窗口 adapter] [status: Blocked] AppLifecycle/Surface 重建 typed 状态 [release: 0.70] [surface: android] [class: feature]
  - 产物：接入真实 Activity phase、Surface 暂停/恢复、窗口焦点及 generation fence；Compose sealed route 跨 Activity 重建保存；UI 销毁只释放观察，导入 URL 继续以 Android Intent 为源。
  - 依赖：BANDROID-003、004。
  - 验收：Rust/Kotlin 生命周期迁移与 wire-code 合成测试通过；AppRoute 全状态保存/恢复测试通过。
  - 当前证据：192 passed；194/194；3/3。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：锁屏、后台、旋转、分屏 ≥100 次循环真机回执（无 surface panic、无重复 VPN 命令、内存曲线平稳）；取得后同次迁回过去佛。
  - 本板停留期间：合成测试与状态恢复测试已闭环，无剩余本机可执行动作。
- [ ] BANDROID-040.5 [kind: mechanism] [priority: P0] [points: 2] [owner: android IPC adapter] [status: Blocked] Binder death/rebind 与双状态 readback（含 BANDROID-001.2） [release: 0.70] [surface: android] [class: feature]
  - 产物：新 Binder session 放行命令前必须读回 Core 与 VPN state/generation；旧 request、session、Core/VPN generation 与乱序终态不能改写当前 owner 快照。
  - 依赖：BANDROID-040.2/040.4 typed IPC；BANDROID-042.7 typed stop IPC。
  - 验收：Rust fake bridge 与 Kotlin fake transport 覆盖 death/restart/乱序/Unavailable/stale/no-side-effect；nextest 与 Core host JVM 批次通过。
  - 当前证据：`f9d6be76-6996-495b-9b78-b5181ef1046a`；`cc3c0959-7e30-467e-a1a5-15eca68fca48`；`bd01251d-c13c-4bf7-a8d5-f316a852c7f4`；3100 passed；2673/6；13/13。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：真机 APK/设备核对 Compose/Bevy/service 进程与 session、两套 `.so` 链接边界的设备回执；取得后同次迁回过去佛。
  - 本板停留期间：fake bridge 与 JVM 批次已闭环，无剩余本机可执行动作。
- [ ] BANDROID-040.7 [kind: mechanism] [priority: P0] [points: 5] [owner: :vpn owner + contract + Android surface adapters] [status: Blocked] owner-authored VPN snapshot [release: 0.70] [surface: android] [class: feature]
  - 产物：`:vpn` 单次发布 typed `VpnOwnerSnapshot`，含完整 `CoreLifecycleSnapshot` 与 typed failure；Android `SurfaceSnapshot.vpn` 原样承载 owner observation；Compose/Bevy/Slint 读取同一 owner snapshot；旧 integer reply、Android 合成 UI model 与进程本地 revision/cache 入口已退役。
  - 依赖：BANDROID-040.5；BANDROID-042.7 owner-first stop。
  - 验收：Rust/Kotlin 负测与 roundtrip 通过。
  - 当前证据：`f9d6be76-6996-495b-9b78-b5181ef1046a`；`cc3c0959-7e30-467e-a1a5-15eca68fca48`；`bd01251d-c13c-4bf7-a8d5-f316a852c7f4`；3100 passed；2673/6；13/13。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：Compose/Bevy/Slint 三端同 revision 设备记录与 owner 重绑 readback/adopt 设备观察；取得后同次迁回过去佛。
  - 本板停留期间：负测与 roundtrip 已闭环，无剩余本机可执行动作。
- [ ] BANDROID-040.8 [kind: mechanism] [priority: P0] [points: 5] [owner: Android :vpn typed IPC + Rust credential owner] [status: Blocked] Age credential owner operation with sensitive transport [release: 0.70] [surface: android] [class: feature]
  - 产物：新增 scope/selection/revision-fenced Age credential read/set/clear owner operations；密钥经一次性 typed sensitive payload 传输，不进入 JSON command, snapshot, reply, log or profile state；Rust 在 owner 侧构造并清理 `AgePrivateKey`，仅返回非敏感状态/revision readback。
  - 依赖：BANDROID-040.2/.3/.5/.7；CORE-020.1/.2；SLINT-014。
  - 验收：fake/nextest 与 Kotlin host tests 覆盖 wrong scope、stale selection/revision、owner death/cancel、无效/超长 key、readback 与零 secret 泄漏；旧 Age unsupported consumer path 由 SLINT-014 迁移，package verification 留 CORE-UI-002。
  - 当前证据：`254253dc-4c7a-4a20-bccc-171b0a30664b`；`d4df4dfc-df6f-4fe4-a059-dcb58ed06b78`；`29bd657b-9053-426d-b976-267835be958f`；1271 passed；191 passed；1226 passed。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：Compose APK 提交 Age 凭据 read/set/clear 的双进程 Binder readback 记录与无 secret 泄漏核验；取得后同次迁回过去佛。
  - 本板停留期间：fake/nextest 与 Kotlin host 批次已闭环，无剩余本机可执行动作。
- [ ] BANDROID-042.5c [kind: mechanism] [priority: P0] [points: 3] [owner: :vpn owner + Android bridge + Mihomo validator] [status: Blocked] 暂停 Core 时的原生配置校验 [release: 0.70] [surface: android] [class: feature]
  - 产物：`:vpn` owner 对临时候选调用同 ABI Mihomo `-t`；请求绑定 workspace/launch identity、候选 digest、request ID 与有界 budget；owner 收到请求后建立 elapsedRealtime deadline；不启动 Core、不写 active workspace。
  - 依赖：CORE-013.4、BANDROID-040.3/.7。
  - 验收：Stopped/Failed/Running 的 foreign/stale/native-invalid 均零写入；receipt identity/digest 精确匹配；超时清理子进程和候选；缺 binary/owner IPC typed fail closed。
  - 当前证据：`f4e0ff30-a311-4ac5-90fa-221a77e35d8d`；`a62d1717-5d4d-4c2a-80cc-55fc803b6dad`；15/15；234 passed；183/183。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：同 ABI 候选 APK 在 Core Stopped 下的 `-t` 子进程与回执归档设备记录；取得后同次迁回过去佛。
  - 本板停留期间：本地批次已闭环，无剩余本机可执行动作。

- [ ] BANDROID-043.4 [kind: mechanism] [priority: P1] [points: 2] [owner: Rust AndroidBridge seam] [status: Blocked] 同步 JNI host 等待改为 request-ID 异步回调 [release: 0.70] [surface: android] [class: feature]
  - 产物：Rust application await typed owner reply；Kotlin 用单一有界 executor、Application 持有的 Binder client 与同一绝对 deadline；timeout/cancel 按 request ID 撤销并丢弃迟到回执，不得从缓存伪造成功；凭据写删结果为 `Applied/Rejected` enum。
  - 依赖：BANDROID-043.3。
  - 验收：乱序、容量、超时、取消与迟到回执有行为覆盖。
  - 当前证据：`cd4c91fa-ba43-46b8-a94c-6e1a92a9bca7`；6/6；183/183。
  - 阻塞方：ARM64 Android 物理设备。
  - 解锁条件：真机实际运行证据；取得后同次迁回过去佛。
  - 本板停留期间：行为覆盖已闭环，无剩余本机可执行动作。

## 二、受控 tag CI 回执（`v0.51.0` tag 已打，1 条 / 2 pt）

> 本节的共同前置已满足：**`v0.51.0` tag 已于 2026-10-21 推到远端，指向 `60ad2ed`**（页面模型收编批次的收口提交），`main` 同步在该提交。三条流水线同时起跑：`release` run `39561908722`（tag-only）、`release-neutral-crates` run `39561908671`、`main-gate` run `39561877283`（绿）。**tag 回执现状**：`release` 的 validate 与 **test-gate 全绿**（全仓 nextest 在网络隔离命名空间里跑完），**四条桌面构建腿全绿**（x86_64/aarch64 Linux 与 x86_64/aarch64 Windows），**Android 腿按设计 fail closed**（`Resolve the release signing material` 缺四个用户 keystore secret），因此 `Generate Manifest & Publish Release` 被跳过——**没有产出未签名的发布件**。`release-neutral-crates` 当时也按设计 fail closed（缺 `CARGO_REGISTRY_TOKEN`，未发布任何 crate）；**b270 已解除**：七个 neutral crate 已在本机按强制顺序上架 crates.io 0.68.4，该流水线的凭证与依赖两侧都不再是阻塞。两次前置失败已修并复跑：parity 证据解析的锚点名（`logs-search-highlight/iced/scenario` 指向了被迁移改回的测试名）与 runner 磁盘（测试门禁的构建写爆根分区，改为只保留行号表并回收镜像里用不到的工具链）。**Android 腿按设计 fail closed**：`release.yml` 的签名前置要求四个用户 keystore secret（`RELEASE_KEYSTORE_BASE64`／`RELEASE_KEYSTORE_PASSWORD`／`RELEASE_KEY_ALIAS`／`RELEASE_KEY_PASSWORD`），缺失时在 Gradle 配置期即以缺失清单失败，debug key 不再为任何 release 产物背书。因此本节条目的剩余阻塞方是**用户 secrets 与受控 runner 的真实产物**，而不是「尚未打 tag」。既有 `v0.50.0` tag 仍指向旧提交 `58158da6`，其 run 回执绑定的是旧代码，不覆盖当前代码。

- [ ] BANDROID-020.1 [kind: infra] [priority: P0] [points: 2] [owner: toolchain baseline] [status: Blocked] Android SDK/NDK/Gradle/JDK 基线与核对 [release: 0.70] [surface: android] [class: feature]
  - 产物：SDK/NDK/JDK 值统一由 `android/toolchain.properties` 提供给 Gradle、CI、模拟器与 Bevy 诊断构建；wrapper 和 Rust 使用各自唯一版本文件；本机/CI 核对由 `scripts/android-toolchain.py check` 执行。
  - 依赖：无。
  - 验收：本机 JDK/Gradle/SDK/NDK/Rust 与登记值匹配；Tag-only CI 在 SDK 安装后运行同一核对；配置漂移由检查拒绝。
  - 当前证据：b284 后 `scripts/android-toolchain.py check` 本机通过（JDK 21.0.13.1+2、Gradle 9.7.1、AGP 9.3.3、KGP 2.4.21、platform 37.0、Build Tools 36.0.0、cmdline-tools 23.0（16111833）、NDK 30.0.16248370、Rust 1.100.1）；`:app:assembleComposeDebug` 产出 universal/arm64/x86_64 三份 APK（universal SHA-256 `47dbc1bc…`）。
  - 阻塞方：受控 tag release runner（CI 侧同一核对尚未执行）。
  - 解锁条件：tag run 中 toolchain 核对步骤的回执；取得后同次迁回过去佛办结。
  - 本板停留期间：本机核对已闭环，无剩余本机可执行动作。
  - **b269 更正**：v0.68.3 的 `release` run `43607216055` 红在 `rustdoc-guard.py --mode docs`，根因同样是私有 `zhuge-ui-kit` Git 依赖；该依赖已退役，本机 7 个 neutral crate 的 `cargo doc` 实测转绿。
  - **b270 更正**：`CARGO_REGISTRY_TOKEN` 也已不再是任何条目的阻塞——七个 neutral crate 已在本机按强制顺序上架 crates.io 0.68.4（顺序门与 dry-run 全绿 `ok=7 / order-gate=0`），本条剩余的阻塞方只有**受控 tag runner 自身的 toolchain 核对回执**。

## 三、用户 secrets 与持久 keystore（1 条 / 3 pt）

- [ ] BANDROID-039.1 [kind: infra] [priority: P0] [points: 3] [owner: release.yml + build.gradle.kts] [status: Blocked] 持久 release keystore 接入 [release: 0.80] [surface: android] [class: feature]
  - 产物：用户/组织持有的 release keystore 与受保护 CI secrets；无 secret 时发布 job 清晰失败，禁止静默退回 debug key。
  - 依赖：**只剩把已生成的钥匙配置成仓库 secrets**（钥匙本身已由第三百三十四批次在本机生成，不再需要外部供给）。
  - 验收：签名产物可复现；私钥不入仓库/日志/APK 输出。
  - 当前证据：release 变体已用专用签名配置读取 keystore 路径/store 密码/key alias/key 密码（typed sum：完整 keystore 或缺失清单）；Gradle 侧 fail closed 已实测——缺 secret 时 `:app:assembleComposeRelease` 配置期失败并列出缺失项，材料齐备时配置通过；**HEAD 起** debug key 不用于任何 release 产物（`0031973` 建立 fail closed，`fbc11307` 于 2026-10-23 一度把 Gradle 退回 `signingConfigs.getByName("debug")` 兜底，`43b71ac9` 于 2026-10-30 恢复 fail closed）。**b333 已把作业侧一并收口**（原「只有 Gradle 这一半 fail closed、作业侧用 `keytool -genkeypair` 现生成写死密码的 keystore 继续签名」的缺口已闭合）：兜底分支与字面量密码从 `release.yml` 删除，`Require the release signing secrets` 前移到 JDK/SDK/NDK 之前，`Verify the release signing identity` 在 APK 上传前逐产物比对 `release/signing-identity.json`；本机按 CI 步骤原文复现三种输入——四 secret 全缺 RC=1 并列出全部缺失项、只缺 `RELEASE_KEY_PASSWORD` RC=1 只点名该项、四项齐备 RC=0 放行，身份步骤在变量未传入时 RC=1（不许空值静默放行）、`status=pending` 时 RC=1（「publish nothing rather than publish unverifiable APKs」）。`main-gate` run `47242933460`（push `e503506b`）**completed success**，234 腿 0 failed / 8 skipped，`structure gate guard` 242 腿 findings=0（`C`）。**b334 已建立签名身份**：Android release 证书本是自签名、无需向任何机构申请——`scripts/release-bootstrap-keystore.sh` 在本机生成持久钥匙（落在仓库**之外**的 $HOME/.local/share/musicfrog-release）并自动 `--record`，台账现 `status=established`、唯一指纹 `a360de84d6f3c39c…`，与 `v0.68.2` / `v0.68.7` 两把历史钥匙均不同（应当如此）。**剩余唯一开放面**：把该钥匙与口令配成四个仓库 secrets——本机 `gh` 令牌对公开仓库无 secrets 写权限（403、`admin:false`），只有仓库属主能上传（命令由该脚本打印，口令不经聊天、不经 argv）。上传后一次受控 tag run 可同时取证「缺 secret 即真失败」与「产物指纹与台账一致」两条 C 级回执；未来佛 `BANDROID-039.2` 另需连续两个新钥候选加 ARM64 真机，本批不宣称解锁。
  - 阻塞方：用户提供的持久 release keystore 与 CI secrets。
  - 解锁条件：用户下发 keystore/alias/password 并完成 secret 配置后的发布 job 回执；取得后同次迁回过去佛办结。
  - 本板停留期间：仓库侧（Gradle + 发布作业）fail-closed 已闭环、实测并已进 CI 绿；剩余闭环只依赖用户 secrets 与一次受控 tag run。
  - 已发布产物的既有事实（b332 读公开 release 资产签名证书，L）：**`v0.68.2` 的 release APK 签名者是 `CN=Android Debug`（SHA-256 `5a66d92576b90d0a…`）**，正是 `fbc11307` 那三天 Gradle debug 兜底的产物；`v0.68.7` 是作业侧 `keytool` 现生成的 `CN=MusicFrog Infiltrator, OU=Release`（`02404fc68553922d…`）。两者不同 ⇒ 已装 0.68.2 的用户无法覆盖升级到 0.68.7。**私钥从未入库**：全 1043 个提交的新增文件名中 `.jks`/`.keystore`/`.p12`/`.pk8`/`.pfx` **0 个**，工作树亦 0 个；keystore 只在 `$RUNNER_TEMP`（0600）且由 `if: always()` 删除；同一公开密码也重建不出那把 key（本机同参数连跑两次 `keytool -genkeypair` 指纹不同），所以这是**发布者身份不稳定/不可核验**，不是机密泄漏。

## 四、crates.io 上架与发布顺序门（0 条 / 0 pt，已清空）

> 本节的外部阻塞已全部解除，条目同次迁出：**`PUB-001.3` / `PUB-003.2` / `PUB-003.3`
> 三条办结归档**（第二百七十批次，L 级回执：crates.io 上 `lurker-core-contract 0.68.4` →
> `lurker-core-ports` → `lurker-engine-runtime` → `lurker-profile-store` →
> `lurker-ui-presentation` → `mihomo-driver 0.68.4` → `singbox-driver 0.68.4` 顺序上架完成，
> 七个 crate 的 `cargo publish --dry-run` 全绿 `ok=7 / order-gate=0 / packaging-failure=0`）；
> **`PUB-006.12` 迁回[现在佛](CODE_TODO.md)**——它不再是环境阻塞条目：依赖链
> `PUB-006.1`～`PUB-006.11` 早已全部归档，crates.io 上架凭证的阻塞已消失，
> 剩下的「版本基线冻结 + 校验和清单 + 签名草案 + Release Notes」全部是本机可执行动作，
> 按「可推条目禁止留在本板」必须迁到可推看板。

## 五、异构目标机与被禁平台 target（1 条 / 5 pt）

- [ ] GAP-3.2 [kind: mechanism] [priority: P2] [points: 5] [owner: ios] [status: Blocked] iOS target 与应用骨架 [release: 0.70] [surface: mixed] [class: feature]
  - 产物：`aarch64-apple-ios` 构建、应用包与 NetworkExtension 骨架。
  - 依赖：Apple target 解禁。
  - 验收：真实 target 构建 + 包结构检查；当前只有 626 行 host stub。
  - 当前证据：无（当前只有 626 行 host stub）；0.70 已在平台矩阵正式裁决「不交付 iOS 产品载体」，本条继续只等 Apple target 解禁，不在 0.70 内伪装为在计划中。
  - 阻塞方：Apple target 解禁与 macOS 工具链。
  - 解锁条件：`aarch64-apple-ios` 真实构建与包结构检查回执；取得后同次迁回未来佛办结。
  - 本板停留期间：被 deferral guard 显式禁止，本条无本机动作。

## 五a、上游工具链稳定版（0 条 / 0 pt，已清空）

> `REL-0745` 已由 b321 收口并迁入[过去佛](CODE_TODO_PAST.md) §12.142：KGP 2.5.0 稳定版发布后，
> 本仓按配套最新线升 AGP 9.5.3 / Gradle 9.9.3 / KGP 2.5.0 / compileSdk 37.2，三 flavor AAR metadata
> 与 `:core-host-tests:test` 全绿；三 flavor release 与 `:app:androidLintGate` 仍归 `REL-0719` 的统一发布批次。

## 六、桌面离屏台架与宿主读屏环境（外部环境阻塞，2 条 / 6 pt）

- [ ] EFFECTS-049 [kind: a11y] [priority: P1] [points: 3] [owner: 三大 UI owner] [status: Blocked] 辅助功能读屏树（AccessKit）标准角色注册（#196） [release: 0.70] [surface: mixed] [class: feature]
  - 产物：实现 #196 为 Iced、Bevy、Slint 常用控件注册 AccessibleRole、AccessibleName 与操作动作。
  - 依赖：无。
  - 验收：系统读屏软件（如 Orca / NVDA）能正确读出核心按钮角色、标签与状态。
  - 当前证据：三端注册面已在树：Bevy 挂真实 accesskit::Node，Slint 内建 accessible-role/label，Iced 共享语法标签 + hover tooltip；单测全绿。
  - 阻塞方：系统读屏软件实机运行环境（Orca / NVDA）。
  - 解锁条件：真实读屏环境下的读屏事件与回执；取得后同次迁回未来佛办结。
  - 本板停留期间：代码级语义树与语法注册已闭环，无独立本机动作。

- [ ] EFFECTS-050 [kind: evidence] [priority: P1] [points: 3] [owner: scripts/parity] [status: Blocked] 虚拟 Wayland 离屏取证与双视口像素级回归矩阵（#197~#200） [release: 0.70] [surface: infra] [class: evidence]
  - 产物：实现 #197 虚拟 Wayland（Niri IPC）离屏截屏管线、#198 双视口全业务黑盒像素差自动化回归、#199 Android 三 Flavor 交互截图自动化、#200 全平台矩阵验收报告生成器。
  - 依赖：三大 UI 实施完成。
  - 验收：CI 流水线一键复跑所有 UI 双视口像素差比对，无感知视觉退化被拒。
  - 当前证据：#198 interaction_delta、#200 parity 注册表已闭环；#199 由 PARITY-001.4 办结；scripts/parity/wayland_offscreen_capture.sh 已交付。
  - 阻塞方：CI Wayland/Niri 离线台架运行环境。
  - 解锁条件：带 niri 的离线台架实跑与 CI 接线回执；取得后同次迁回未来佛办结。
  - 本板停留期间：脚本与离线管线已闭环，无独立本机动作。

## 七、跨板交叉索引（阻塞腿随条目本体推进）

| 条目 | 所在看板 | 阻塞腿 | 阻塞方 | 本板状态 |
| --- | --- | --- | --- | --- |
| EFFECTS-046 | [过去佛](CODE_TODO_PAST.md) | Windows 11 DWM 亚克力/云母与 macOS NSVisualEffectView 混成的**原生材质像素回执** | Windows 11 / macOS 实机或对应 CI 渲染环境 | 随条目本体推进，条目本体不因该腿阻塞 |
| EFFECTS-047 | [过去佛](CODE_TODO_PAST.md) | Android 真机的 Activity 挂起恢复无黑屏与列表滑动不误触发子项点击的**实机截图回执** | ARM64 物理设备（Android flavor） | 随条目本体推进，条目本体不因该腿阻塞 |
| BANDROID-039.2 | 本板 §三 | 设备升级腿 | ARM64 物理设备 | 随条目本体推进 |

## 八、迁出记录

| 迁出日期 | 条目 | 原阻塞方 | 迁回看板 | 证据身份 |
| --- | --- | --- | --- | --- |
| 2026-11-15 | `PUB-001.3` | crates.io 上架（`lurker-core-contract` 未发布） | 办结归档 | crates.io `lurker-profile-store 0.68.4` + `cargo publish --dry-run` 全链 `ok=7 / order-gate=0`（L） |
| 2026-11-15 | `PUB-003.2` | 统一发布批次（crates.io 顺序上架门） | 办结归档 | crates.io 七包按强制顺序上架完成（`mihomo-driver` / `singbox-driver` 0.68.4 实际在库）（L） |
| 2026-11-15 | `PUB-003.3` | 1.0-M1 crates.io 发布顺序门 | 办结归档 | crates.io `lurker-engine-runtime 0.68.4` + `cargo publish --dry-run` 通过（L） |
| 2026-11-15 | `PUB-006.12` | crates.io 上架凭证与 GPG 签名材料 | [现在佛](CODE_TODO.md) §0.4 | 依赖链 `PUB-006.1`～`PUB-006.11` 早已全部归档；上架凭证阻塞消失，剩余动作本机可执行（L） |

## 九、登记说明

- 本板是三佛体系的环境阻塞层，与[现在佛](CODE_TODO.md)、[过去佛](CODE_TODO_PAST.md)互斥：同一条目只能在一块板上登记正文。
- 阻塞原因消失后必须同次迁出并登记，不得在本板长期停放可推条目。
- 模拟器（`-M`）与真机（`-D`）证据要求仍内聚在条目本体；本板只承载「整体不可推进」的环境门槛。
