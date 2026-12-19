# MusicFrog 工程 TODO · 过去佛（35条待验证；归档见 [TODO.md](../TODO.md) 第一百零八批次）

> 层级：L4

## 0. 编写规则

- 本文件里的工作仍未办结：已有实现包等待验证批次、正式产品采用或最终证据复验。已有局部 PASS 不自动变成完整验收。
- **四佛体系（无体外孤岛看板）：**模拟器（`-M`）与 ARM64 真机（`-D`）实机验收条件直接内聚在对应条目的“待验证”中；不设外部 `MACHINE_TODO` 孤岛看板，一处看清代码实现、单元测试与实机验收全貌。
- **执行标准（2026-10-20 起强制）：** 底层结构不够就扩 owner 结构，禁止再塞 `bool`/`Option`；组合优于继承；field 归 field、表现归表现、事务归 owner；每个事实只有一个真源，不留第二份缓存；非身份改动不碰 wire/快照/语料，身份改动集中一次做完。
- **本板只放可推条目：**条目的下一个可执行动作必须能在当前环境完成（统一 nextest/clippy/guard 批次、本地 Gradle 与模拟器 M1、本地真实引擎二进制 smoke、`cargo package`/dry-run）。剩余闭环动作全部依赖外部环境（ARM64 真机、受控 tag CI、用户 secrets、crates.io 上架凭证、异构目标机）的条目，整条迁入[斗战胜佛](CODE_TODO_BLOCKED.md)，本板不得预占。
- 每次先读 task 的验收、依赖与当前证据身份，执行最低充分验证；前置未满足保持 Blocked，验证发现实现缺口则把修复任务回流[现在佛](CODE_TODO.md)。凡发现底层架构未决或在上层修补规避底层问题的条目，不得标为 Integrated 或通过验证，必须将修复与底层裁决任务回流现在佛。
- 验证收口通过后，把条目从看板删除并在 [TODO.md](../TODO.md) 登记归档；不在本文件长期驻留已验证成果。
- `Integrated` 表示实现包已进入工作区、只剩验证/收口；位置不授予验证结论。若仅缺设备/真机证据，在待验证字段中明确标注，本条保持 Integrated 并注明设备依赖；只有实现依赖任务尚未完成时才标 Blocked。外部不可解条件（无真机、等 tag CI、等用户 secrets）不阻塞统一验证批次对其它条目的批量解锁。
- 迁移必须同次移出/移入（含整条正文），保持稳定 task ID、owner、依赖、验收与 points。
- **并行工流与验证纪律（2026-10-20 起强制）：** 并行开发按文件所有权切分，编译不通过的半成品不得放进会被 `cargo nextest --workspace`、结构门或 capture 构建扫到的路径（WIP 先放草稿或 `.evidence/wip/`）；开发期只跑受影响包，全仓 `cargo nextest --workspace` 与全量结构门统一放到收尾批次只跑一次；共享 `/tmp` 配额、cargo lane 争用与合成器起栈失败等外部故障先判定归属，只修本切片能修的那一类。
- 当前证据行只保留 run ID 与计数；完整证据文本见 `.evidence/CODE_TODO_PAST_EVIDENCE.md`（本地，不入库）。

## 0.1 2026-11-11 第二百零六统一验证批次

- `cargo nextest run --locked --workspace --features infiltrator-iced/capture-tools,infiltrator-bevy-ui/capture-tools --no-fail-fast --build-jobs 4 --test-threads 4`：**6716/6716 passed，15 skipped**。
- `cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`：exit 0。
- `resolve_surface_evidence.py`：`status=pass registry=True discovery=True anchors=360 dangling=0 cells=180 aligned=0 unclosed=180`；本次未给所有表面选定具体 product build IDs 与 pixel receipts，故不把 `ready` cell 误记为已验收。
- `check-structure.sh`：唯一红项为另一会话持有的 Bevy `runtime-dark` / `overview-dark` PNG 别名差异；保留原 owner 文件，四条 Integrated 不办结。
- 本批修正三处真实门禁缺陷：Bevy Android 帧观测把路径绑定到 `Android { internal_data_path }` typed variant，消除 `capture-tools` Clippy 未使用参数；Iced 导航唯一性计数只在其 capture/test 消费端编译；Bevy `rules-list-editor` scenario anchor 改为 HEAD 实际存在的测试名。定向 Bevy **831/831**、Iced **638/638** 均通过。

## 一、Android VPN 生命周期与系统服务（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零六批次）
## 二、Android IPC 与 Kotlin Host 边界（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 三、UI 表面与组件（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 五、发布流水线与 parity 管线（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 十四、真实二进制与 Android 取证（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零六批次）
## 十六、真实引擎测速（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

### 10.4 Layer 3: Bevy UI 0.20 渲染管线与 WESL 材质深化（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

### 12.1 Slint 桌面 GPU 后端（0条，已清空；EFFECTS-036 与 SLINTUI-001 已由第一百零五批次办结归档）

### 12.3 画质自适应与读屏树（0条，已清空；EFFECTS-049 外部环境读屏腿已转入斗战胜佛 §六）
### 12.4 离屏取证与验收报告（0条，已清空；EFFECTS-050 外部环境 Niri CI 腿已转入斗战胜佛 §六）
### 12.18 Slint 无框一体化窗口（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.38 Android 12+ 动态壁纸 Monet 取色与分应用代理高清图标选择器交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.47 Android 三 flavor 可重复的 Forest 默认业务采集与显式主题巡检交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零六批次）

## 12.57 产品、桌面托盘与 Android 图标资产一致性审计交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.63 三端信息架构与交互模型对齐（词表/字段/语义色）交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.64 桌面托盘宿主与彩色状态图标交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.65 自定义无框窗口标题栏（CSD）、实时流量胶囊与多端统一系统窗管交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.66 桌面侧栏系统材质效果与诚实降级交付（0条，已清空；归档见 [TODO.md](../TODO.md) 第一百零四批次）

## 12.95 0.70 依赖升级段（4条待验证；b274 实现，待统一批次与产物证据）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0723` | `Integrated` / P1 | 2 | Cargo.toml + Cargo.lock + rust-toolchain.toml（**纯 patch 族一批升**：Rust 工具链 1.100.0→**1.100.1**〔原表 `1.101.0` 不存在，已勘误〕、`sqlx` 0.9.1、`syn` 3.0.10、`url` 2.5.9、`brotli` 9.1.3、`log` 0.4.35、`anyhow` 1.0.105、`ksni` 0.3.8、`toml` 1.2.3、**`notify-rust` 4.19.0 与 `keyring` 4.2.0 的声明版本对齐到 lock 实际解析值**） | `REL-0701`（门禁先可信，否则升级回归无处可测）  [release: 0.70] [surface: mixed] [class: feature] |
| `REL-0724` | `Integrated` / P1 | 2 | crates/infiltrator-desktop + crates/infiltrator-iced + Cargo.toml（**托盘族一批升**：`muda` 0.19→0.22、`tray-icon` 0.24→0.27；两族都在 `infiltrator-desktop` 的共享托盘 seam 与 `infiltrator-iced` 的宿主里） | `REL-0723`  [release: 0.70] [surface: iced] [class: feature] |
| `REL-0725` | `Integrated` / P1 | 1 | crates/mihomo-dav-sync + Cargo.toml（**`md5` 0.7→0.8**：只影响 WebDAV 同步的内容哈希 `md5::compute`，是内容寻址不是安全哈希，语义不变） | `REL-0723`  [release: 0.70] [surface: core] [class: feature] |
| `REL-0726` | `Integrated` / P0 | 5 | crates/infiltrator-slint + Cargo.toml + scripts/quality（**Slint 1.18.1 → 1.19.1**：独立评审级升级；Slint 的 Android activity backend 与 renderer feature closure 是本仓原生产品 ABI 的一部分） | `REL-0723`、`REL-0701`  [release: 0.70] [surface: android] [class: feature] |

**共同诚实边界（b274）**：四条都只到 `L`（本机）证据。`Cargo.lock` 已重解析、`cargo check
--workspace --all-targets` / `clippy -D warnings` / `fmt --check` / `cargo deny` 四项全绿、
结构门 220 腿 0 失败。**未取得** Windows/macOS 产物证据、Slint 211 帧重采、Linux 托盘与通知的
真实可见性回执——按上游依赖升级文档，缺任一项只能写「部分」，不得写「已验证」。

**`REL-0723` 纯 patch 族已升到 crate/测试层（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`Cargo.toml` 声明 + `Cargo.lock` 全部对齐到 registry 最新，
> 两处「声明落后于 lock」的漂移已消除（`notify-rust` 4.12→4.19.0、`keyring` 4.1→4.2.0）。
> **一处事实勘误**：原条目写的「Rust 工具链 1.100.0→1.101.0」**不存在**——`rust-lang` dist 当日
> 实测 stable = `1.100.1`（1.101 尚未发布）。已把 `rust-toolchain.toml`、`Cargo.toml rust-version`
> 与 8 个 workflow 的 `dtolnay/rust-toolchain@` 全部同步到 `1.100.1`，
> `toolchain-consistency-guard --mode enforce` = 0。
> 已实测：`cargo check --workspace --all-targets` **RC=0**；`cargo clippy --workspace --all-targets
> -- -D warnings` **RC=0**；`cargo fmt --all -- --check` **0 偏差**；
> `cargo deny check advisories bans licenses sources` **四项全 ok**。
> **本条仍未办结的部分**：`cargo nextest --workspace` 全量批次与 Windows/macOS 产物证据。

**`REL-0726` Slint 1.19.1 已升级到 crate/测试层（5 pt / `Integrated`；像素与 Android 产物未验证）**：
> **2026-12-01 施工回执（L，本机）**：`slint`/`slint-build`/`slint-macros` 全部 lock 到 `1.19.1`；
> `compat-1-18` **仍然存在且仍被 1.19.1 强制要求**（`slint-1.19.1/src/lib.rs:217` 是
> `compile_error!` 守卫）——**不存在 `compat-1-19`，不要改这个字符串**。
> `renderer-software` / `software-renderer-systemfonts` / `software-renderer-path` 三个 feature 名未变。
> 已实测 `cargo nextest run -p infiltrator-slint` = **399/399 通过**、全仓 `cargo check --all-targets` 通过。
> **一个必须钉死的坑**：1.19 引入 editions，本仓没有 `slint-project.json`、`build.rs` 也没调
> `.with_edition()`，编译器只推一条 info 并**保持 1.18 布局语义**。**禁止顺手加 `with_edition((1,19))`**：
> 一旦切 edition，`layout.rs` 的 `fixed_cell_width` 才生效、`if`/`for` 生成元素会计入父布局尺寸，
> `page_editor.slint` / `page_proxies.slint` 等大量 `for ... : VerticalLayout` 的页面像素会全部变。
> **本条仍未办结的部分**：Slint 全量 211 帧重采 + 别名刷新（属 `REL-0710`），以及
> Windows/Linux/Android 三面产物证据——按上游依赖升级文档，缺任一项不得写「已验证」。

**`REL-0724` 托盘族跨三个 minor，但影响面收敛在两个 crate（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`muda` 0.22.0 / `tray-icon` 0.27.0 已 lock。
> **唯一编译破坏点**：`muda::MenuEvent::set_event_handler` 从泛型 `F: Fn(MenuEvent)` 改成
> 具体类型 `Option<MenuEventHandler>`（= `Arc<dyn Fn(MenuEvent) + Send + Sync>`），
> 且**没有任何 `From` 实现**，所以 `crates/infiltrator-desktop/src/tray/native.rs` 的
> `Some(|event| ...)` 必须显式 `Arc::new(...)`；返回值也从 `()` 变成 `Option<MenuEventHandler>`，
> 已用 `let _ =` 明确丢弃。`tray-icon` 的事件枚举与 handler 签名**未变**，无需改。
> **一个必须记录的残留事实**：lock 里同时存在 `muda 0.21.2`（由 `i-slint-backend-winit 1.19.1`
> 无条件启用 `winit/muda` 引入）与 `muda 0.22.0`（我们与 `tray-icon` 用）。muda 上游明写
> 「每个 SemVer 不兼容版本各有自己的 handler 与 receiver」——当前托盘菜单与 Slint 窗口菜单栏
> **不共享菜单对象**，所以不会立刻串台；但若将来两者要看到同一批事件，会静默丢事件。
> 这条已写进 `native.rs` 的模块文档，不得靠「能编译」当作已解决。
> **本条仍未办结的部分**：Linux 托盘/通知真实可见性、Windows/macOS 后端构建。

**`REL-0725` `md5` 升到 0.8 的影响面只有 WebDAV 内容寻址（1 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`md5 0.8.1` 已 lock。`md5::compute<T: AsRef<[u8]>>`
> 签名**未变**、`Digest` 仍实现 `LowerHex`，所以 `format!("{:x}", md5::compute(..))` 一行都不用改
> （实测生产调用 4 处：`sync-engine/src/executor.rs` 两处、`indexer/src/lib.rs`、`infiltrator-domain/src/rules/provider_store.rs`）。
> `Context::compute` 被标记 deprecated，但本仓**零调用** `Context`，不受影响。
> `mihomo-version/src/verify.rs` 与 `channel.rs` 里的 `md5:` 字面量是**格式夹具**，未改动。
> 已实测 `cargo nextest run -p sync-engine -p indexer -p infiltrator-domain -p mihomo-version`
> = **760/760 通过**，含钉死 `900150983cd24fb0d6963f7d28e17f72` 的哈希用例。

## 12.96 0.70 门禁可信段与依赖升级段收口（4条待统一批次销账；b276 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0701` | `Integrated` / P0 | 3 | scripts/quality（`ci-dependencies-guard` + `structure_gate_ownership` 的跳过第三态）+ scripts/parity（`space_utilization` 的 0 帧假绿）  [release: 0.70] [surface: infra] [class: feature] |
| `REL-0702` | `Integrated` / P0 | 2 | scripts/quality（`check-structure.sh` 的 `cargo fmt` 腿 + `structure-gate-guard` 的 planted 负例）  [release: 0.70] [surface: infra] [class: feature] |
| `REL-0727` | `Integrated` / P0 | 3 | android/（AGP 9.3.3 + Gradle 9.7.1 同批升） + scripts/android-toolchain.py  [release: 0.70] [surface: android] [class: feature] |
| `REL-0728` | `Integrated` / P1 | 2 | Cargo.toml + scripts/quality/semver-compat-guard.py + 7 个中性 crate 与 22 个产品 manifest  [release: 0.70] [surface: infra] [class: feature] |

**`REL-0701` 门禁可信段：三处假绿/假红逐一收口（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：子代理只读审计后确认三件事中 A（依赖真源）与 D（`.evidence` 腿归属）已成立，B（跳过第三态）缺「列出的腿必须真的跳过」这一方向，C（`space_utilization` 假绿）仍能复现。逐条修复：
> ① **C 的假绿**：`space_utilization.py` 在 `measure()` 后新增 `if not results:` 分支——`--enforce` 下返回 **1**（批次被选中但没有任何可测帧，像素腿无判决，不得报 `0 frames judged, violations=0`），非 enforce 下返回 `SKIP_EXIT_CODE`（诚实跳过）。新增两个 planted 自测：`test_a_selected_batch_with_no_pixels_is_not_a_pass`（enforce→1）与 `test_a_selected_batch_with_no_pixels_is_skipped_when_reporting`（report→3）。
> ② **B 的方向缺失**：`structure_gate_ownership.py` 新增 `NO_COMPILE_ONLY_SKIPS = {RUSTDOC_DOCS}`（只由 no-compile 标志门控、不读任何 capture/构建产物的腿），`structure-gate-guard.skip_findings(..., no_compile=)` 在 `MUSICFROG_NO_COMPILE_GATE` 树里要求它**必须**跳过——绿了即说明它忽略了标志、标准被静默变成通过。其余 6 条腿的跳过依赖 git-ignored `.evidence/` 或构建产物，**不在守卫里重新推导**（那会造出模块明令禁止的第二真源），由腿自己决定。新增三个自测：`test_a_flag_only_leg_must_skip_in_a_no_compilation_tree`、`test_a_flag_only_leg_that_skips_is_accepted`、`test_the_flag_only_rule_is_off_outside_a_no_compilation_tree`。
> ③ 实测：`MUSICFROG_NO_COMPILE_GATE=1 python3 scripts/quality/rustdoc-guard.py --mode docs` → **RC=3**（跳过）；空 skips.tsv 下守卫报 `leg must skip ... but did not`，带该腿跳过则 `findings=0`。
> 证据：`ci-dependencies-guard --mode enforce` findings=0、`--self-test` 10/10；`structure-gate-guard --self-test` **22/22**；`structure_gate_ownership --self-test` **8/8**；`space_utilization --self-test` **79/79**；结构门 **221 腿 0 failed / 6 合法跳过**。

**`REL-0702` 结构门补 `cargo fmt` 腿（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`check-structure.sh` 在 `import-guard --mode enforce` 之后新增 `gate cargo fmt --all -- --check`（与 `main-gate.yml:36` / `parity.yml:63` 逐字同形，不自造宽松变体）。`structure-gate-guard.py` 新增 `FMT_LEG` 静态规则（腿缺失即违规，并拒绝被改写成缺 `--` 的宽松形）+ planted 负例 `test_a_gate_without_the_fmt_leg_is_rejected`。实测 `bash -n` RC=0、`structure-gate-guard` 227 腿 findings=0、`--self-test` 19→22 全绿（含本批三例）、`cargo fmt --all -- --check` RC=0。

**`REL-0727` AGP + Gradle 同批升，但采纳的是配套最新而非绝对最新（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：先按看板原案（AGP 9.5.3 + Gradle 9.9.3）实测，发现 AGP 9.5.3 的 `VersionCheckPlugin` 字节码声明 `Minimum supported Gradle version is 9.6.0`，而 **KGP 2.4.21（最新稳定版）官方完整支持只到 AGP 9.3.1 / Gradle 9.7.0**；越过这条线需要 KGP 2.5.0，而 2.5.0 当前只有 `-RC2`。隔离探针实测 AGP 9.5.3 + Gradle 9.9.3 + KGP 2.4.21 能构建，但那是「官方窗口之外恰好能跑」，不是配套最新。**裁决采纳 AGP 9.3.3 + Gradle 9.7.1**——9.3 / 9.7 补丁线内的最新，仍在 KGP 2.4.21 窗口内。改动：`android/build.gradle.kts`（9.3.1→9.3.3）、`android/gradle/wrapper/gradle-wrapper.properties`（9.7.0→9.7.1）、`scripts/android-toolchain.py` 的 `FULLY_SUPPORTED_ANDROID_GRADLE_TUPLE`（+self-test 夹具）、以及两份 Android 文档里记录的版本事实。实测：`python3 scripts/android-toolchain.py check` 全绿（JDK 21 / Gradle 9.7.1 / AGP 9.3.3 / KGP 2.4.21 匹配 reviewed tuple）；真实仓库 `./gradlew :app:tasks --no-configuration-cache` **BUILD SUCCESSFUL**；`toolchain-consistency-guard`、`android-bevy-driver-dependency-guard`、`android-product-identity-guard`、`ci-trigger-guard` 全绿。
> **本条仍未办结的部分**：三 flavor 的 `assemble*Release` 完整构建与 `ktlintCheck`/`detekt`/`lint` 在 9.7.1/9.3.3 上的复跑（属统一批次 + `REL-0719` 的产物证据）；APK 仍绑定旧源码 SHA。

**`REL-0728` 七个中性 crate 版本归属独立化到 `1.0.0-rc.1`（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：七个中性 crate 的 `version.workspace = true` 改为显式 `version = "1.0.0-rc.1"`；22 个产品 manifest 里 32 条指向中性 crate 的路径依赖 `version` 从 `0.68.7` 改为 `1.0.0-rc.1`；`Cargo.lock` 与 `android/bevy-host/driver/Cargo.lock` 的七个中性包版本同步。**根因是版本模型**：`semver-compat-guard` 原本读 `[workspace.package].version` 判定七个中性 crate，产品版本一升就误判基线失配；改为 `_crate_version(root, crate)` 逐 crate 读各自 manifest（继承 workspace 的 crate 仍回退到 workspace，迁移期可用），`build_baseline` 与 `structure_problems` 同口径。一处测试夹具同步：`test_neutral_release_guard.py` 的 `workspace_version()` 改为读中性 crate 自身版本。
> 实测：`semver-compat-guard --mode {structure,check,verify,negative,self-test}` 全绿（verify 0 差异）；`publish-order-guard` 顺序不变；`neutral-release-guard --mode structure` 七条 `1.0.0-rc.1` ready；`public-registry-dependency-guard` total=0；`cargo check --workspace --all-targets` RC=0；`cargo clippy --workspace --all-targets -D warnings` RC=0；`cargo fmt --all -- --check` RC=0；`cargo deny check` 四项 ok；全仓 `cargo nextest --workspace` **6171/6171 通过（15 skipped）**；`cargo publish --dry-run --allow-dirty -p lurker-core-contract` 成功打包 `1.0.0-rc.1`。
> **诚实边界**：全链 `cargo publish --dry-run` 在 `--allow-dirty` 下对后六个 crate 报 `order-gate`（`lurker-core-contract 1.0.0-rc.1` 尚未在 crates.io 上，是发布顺序闸门，不是打包缺陷）；正式 dry-run 要求提交树，本批未提交故七条均 `dirty-tree`。真实签名、crates.io 上架回执仍属未来佛 `PUB-006.5`。

## 12.97 0.70 依赖升级补漏段（2条待统一批次销账；b277 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0730` | `Integrated` / P1 | 3 | Cargo.toml + Cargo.lock + mihomo-driver / mihomo-config / infiltrator-domain / infiltrator-core / infiltrator-desktop（`yaml-rust2 0.11 → 0.13`，lock 0.11.1 → **0.13.2**） | 无  [release: 0.70] [surface: host] [class: feature] |
| `REL-0731` | `Integrated` / P1 | 2 | Cargo.toml + Cargo.lock + crates/infiltrator-android（`uniffi 0.32 → 0.33`，lock 0.32.2 → **0.33.0**，含 `uniffi_bindgen` 与 6 个同族子包） | 无  [release: 0.70] [surface: android] [class: feature] |

**`REL-0730` `yaml-rust2` 跨两个 minor，但 API 面零破坏（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`cargo search yaml-rust2` 实测 registry 最新 `0.13.2`；
> `Cargo.toml` 声明 `0.11` → `0.13`，`cargo update -p yaml-rust2` 把 lock 从 `0.11.1` 升到 `0.13.2`。
> **消费面实测**：`YamlLoader::load_from_str`、`YamlEmitter::new`、`Yaml` 枚举与
> `ScanError` 的 `#[from]` 转换（`mihomo-driver/src/error.rs:27`）签名全部未变，**一行源码未改**。
> 已实测 `cargo check -p mihomo-driver -p mihomo-config -p infiltrator-domain -p infiltrator-core
> -p infiltrator-desktop --all-targets` **RC=0**（唯一输出是 `mihomo-config` 既有的
> unused-dependency 警告，与本次升级无关）。
> **本条仍未办结的部分**：全仓 `nextest --workspace` 统一批次与 Windows/macOS 产物证据；
> `REL-0732` 的第三方声明同步要在本条版本定型后一次做完。

**`REL-0731` `uniffi` 0.33 的 Kotlin 绑定实跑生成通过（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`cargo search uniffi` 实测 registry 最新 `0.33.0`；
> `Cargo.toml` 声明 `0.32` → `0.33`，`cargo update -p uniffi` 把 `uniffi`、`uniffi_bindgen`、
> `uniffi_core`、`uniffi_internal_macros`、`uniffi_macros`、`uniffi_meta`、`uniffi_pipeline`、
> `uniffi_udl` 八个包一起升到 `0.33.0`，并新增 `uniffi_parse_rs 0.33.0` 与 `target-lexicon 0.13.6`。
> **生成器实跑**（不是只看编译）：按 `scripts/android-build.sh:100-105` 的同一命令
> `cargo run -p infiltrator-android --bin uniffi-bindgen -- generate target/debug/libinfiltrator_android.so
> --language kotlin --out-dir /tmp/... --no-format`，产出 `infiltrator_android.kt` **9,273 行**，RC=0。
> `cargo check -p infiltrator-android --all-targets` **RC=0**（仅 `android_logger`/`camino` 两条既有
> unused-dependency 警告）。
> **本条仍未办结的部分**：三 flavor `:core-host-tests` 与 `assemble*Release` 在 0.33 绑定上的复跑
> （需 Android 构建链，属统一批次 + `REL-0719`）；本机未跑 Gradle。

## 12.98 第三方声明与 lock 对齐 + 台账点数复算守卫（2条待统一批次销账；b278 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0732` | `Integrated` / P2 | 2 | 第三方声明文件 + `scripts/quality/license-guard.py`（24 处版本声明对齐 `Cargo.lock`，并把「声明与 lock 不一致」做成守卫判据） | 无（`REL-0730`/`0731` 已定型）  [release: 0.70] [surface: infra] [class: feature] |
| `REL-0733` | `Integrated` / P1 | 2 | `scripts/quality/todo-points-census.py` + `scripts/quality/check-structure.sh`（四板 task/pt 由脚本复算，`TODO.md` 点数表、联合分母、交付率必须与看板相等） | 无  [release: 0.70] [surface: infra] [class: feature] |

**`REL-0732` 声明里的 24 处版本漂移全部对齐，且这类漂移从此有门禁（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：b277 立项时按子集数到 17 处；本批用脚本把
> 第三方声明文件 里**每一处**反引号 `crate` + 版本与 `Cargo.lock` 逐个比对，
> 实测漂移 **24 处**（多出的 7 处是 `wgpu-core-deps-apple`、`wgpu-naga-bridge`、
> `naga-types`、`bit-set`、`parlance`、`font-types`、`arboard` 等在同一段里被 b277 的子集漏掉的条目）。
> 逐条改为 lock 实解析值：`wgpu*`/`naga*` 30.0.1 → **30.0.2**、`bit-set` 0.9.1 → **0.10.0**、
> `parlance` 0.1.0 → **0.1.1**、`font-types` 0.12.4 → **0.12.7**、`arboard` 3.6.1 → **3.7.0**、
> `wl-clipboard-rs` 0.9.3 → **0.9.5**、`lazy_static` 1.5.0 → **1.5.1**、
> `disqualified` 1.0.0 → **1.1.0**、`fixedbitset` 0.5.7 → **0.5.9**、`inventory` 0.3.24 → **0.3.25**、
> `ron` 0.12.2 → **0.12.3**、`hexasphere` 18.0.0 → **19.0.0**、`heapless` 0.9.3 → **0.9.4**、
> `blake3` 1.8.7 → **1.8.9**、`ctrlc` 3.5.2 → **3.5.3**、`nix` 0.31.3 → **0.32.0**。
> **同时补登记两条此前只写「旧版仍在锁里」却没说清是谁拉进来的双线**：
> `parley`/`parley_data`/`fontique`/`parley_engine`/`parley_emoji` 的 **0.12 线**（Slint 1.19.1 引入，
> 与 Bevy 的 0.11 线并存，两线都在 lock 里且许可证一致）、`taffy` **0.15.1**（Slint 引入，
> 与 Bevy 的 0.14.0 并存）；`pp-rs` 是 `naga` 的**可选** `glsl-in` 预处理器，本仓未启用该特性，
> 因此它**不在 lock 里**——原文把它写成已入锁的依赖是错的，已改为显式说明。
> **把漂移变成门禁（这才是本条真正的产出）**：`license-guard.py` 此前只查许可证白名单，
> 版本号写错它一声不响（这正是 24 处漂移能长期存活的原因）。新增 `parse_lock_versions()` 与
> `version_problems()`：把通知里每个反引号 `crate` + 版本与 `Cargo.lock` 比对，
> 版本对不上或 crate 不在锁里即报 `Version drift`；确实不入锁的可选项必须在
> `NOT_LOCKED_BY_DESIGN` 里写明理由（当前只有 `pp-rs` 一条）。
> 自测从 3 条扩到 **7/7**，四条新负例分别钉住：锁内版本通过 / 漂移版本被咬 / 不在锁里的 crate 被咬 /
> 已声明例外被放行。
> **证据（L，本机）**：`license-guard --self-test` **7/7 OK**；`--mode enforce`
> `checked=9 licenses, violations=0, version-drift=0`；独立复核脚本实测
> 「通知里 113 处版本引用、0 处与 lock 不符」（此前 24 处不符）。
> **本条仍未办结的部分**：本条只改文档与守卫，不改任何 crate 版本，故不需要平台产物证据；
> 统一批次的 `--workspace` nextest/clippy/fmt 与结构门全腿仍按组批纪律留给收口批。

**`REL-0733` 看板的点数从此由脚本复算，而不是手算（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：b277 声称把口径「钉死」为「现在佛 = 全部未办结、
> 每条点数必须可被脚本复算」，但仓库里**没有任何脚本做这件事**——那一批的数字是手算的。
> 当时的分板数字（现在佛 57/179、过去佛 32/74）与逐行统计一致，**错的是它自己的联合分母**：
> 写 108/305，用的是「未办结 45 条 / 153 pt」，与同一句里声明的「`Integrated` 也计入未办结」
> 直接矛盾；按它自己的口径应为 **120/331**。交付率随之写成 1,274/1,579 = 80.7%，
> 而真分母是 1,274 + 331 = 1,605 → **79.4%**。**口径写对了、算术没跟上，比没写口径更危险**——
> 后来者会信任一个自己无法验证的数。
> **新增 `scripts/quality/todo-points-census.py`**：按三种真实写法普查四板——
> 表格行 `| \`ID\` | state | points |`、明细首行 `- \`ID\` **标题（N pt / \`State\`）**`、
> 清单式 `- [ ] ID … [points: N]`；钉住四条判据：① 每条任务必须在自己那一行声明点数
> （只声明 state 不声明点数 = 假装是任务却藏起体积，直接报错）；② 只有 state 没有点数的叙述性
> bullet 与指向别板/归档的指针**不算任务**（`SPACEUTIL-001` 这类已归档 ID 的回顾段落不重复计数）；
> ③ 同一 ID 不得同时出现在两块板上；④ `TODO.md` 的点数表、联合分母、交付率分子分母与百分比
> 必须等于四板实算值。`--mode report` 供批次作者边改边看，`--mode enforce` 才是门。
> **自测 8/8**：表格行与明细行都被计数 / 只有 state 无点数被咬 / 纯叙述 bullet 不被误咬 /
> 跨板指针不重复计数 / 同 ID 重复被咬 / 过期点数表被咬 / 一致时零 findings / 同一行重复出现只算一次。
> **它第一次运行就抓到 3 条真实漂移**（联合分母、交付率分母、交付率百分比；另外 3 条告警
> 是本批自己迁出 `REL-0732` 造成的分板变化，以及我把归档表头的「明细」误读成「累计」的解析缺陷，
> 后者当场改成读「累计」）。
> 逐条修完后 `--mode enforce` **findings=0**：四板实测 **现在佛 56/177、过去佛 34/78（含本条）、
> 斗战胜佛 16/52、未来佛 15/26，联合 121/333，交付率 1,274/1,607 = 79.3%**。
> **诚实边界**：交付率从 80.7% 降到 79.4% **不是本批新增了工作**——分母一直就是 331，
> 只是 b277 把它写小了 26 pt；再加本条 2 pt 与 `REL-0732` 的迁板，才是 1,607 的真实分母。
> 本条只让账本追上事实。守卫目前只校验「表与板一致」，
> 不校验「板的每一条是否真的可推」（那是 `todo-status-freshness-guard` 与可推性准入的职责）。

## 12.99 b277 遗留的单 crate 依赖核实与升级（1条待统一批次销账；b278 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0734` | `Integrated` / P1 | 3 | Cargo.toml + Cargo.lock + `infiltrator-core` / `infiltrator-domain` / `lurker-profile-store` / `infiltrator-profile-store` / `infiltrator-platform` / `infiltrator-iced` / `infiltrator-slint` / `infiltrator-android`（`windows-sys 0.61 → 0.101`、`base64 0.22 → 0.23`、`getrandom 0.3 → 0.4`、`signal-hook 0.3 → 0.4`、`rfd 0.17 → 0.18`、`tun2 3 → 4`、`tun2proxy` 声明对齐、`camino` 声明对齐） | 无  [release: 0.70] [surface: android] [class: feature] |

**`REL-0734` b277 留下的「未核实」六族全部核实并升级（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：b277 把六族写成「未逐个验证，不写进本批」，
> 本批逐族核实——**其中五族真的落后，一族只是声明对齐**。
> ① `windows-sys 0.61.2 → 0.101.0`（workspace 声明 `0.61 → 0.101`）：0.101.0 的
> `rust-version = 1.85`（本仓 1.100.1）、edition 2024；我们用的五个 feature 与全部符号
> （JobObjects / Threading / FileSystem / Foundation 的 12 个符号）都在原位；
> `cargo check -p infiltrator-desktop -p infiltrator-platform -p lurker-profile-store
> -p mihomo-driver -p infiltrator-shared --target x86_64-pc-windows-gnu --all-targets` **RC=0**，
> `cargo tree -i windows-sys@0.101.0` 实测我们自己的包已解析到 0.101.0，
> lock 里 0.45/0.52/0.59/0.61.2 只剩 `mio`/`socket2`/`tokio`/`zip`/`keyring`/`tempfile`/`signal-hook`
> 等上游传递依赖。② `base64 0.22.1 → 0.23.1`（`infiltrator-core` / `infiltrator-domain`）：
> `Engine` / `general_purpose::STANDARD` / `DecodeError` 未变，两包 `--all-targets` **RC=0**。
> ③ `getrandom 0.3.4 → 0.4.3`（两个 profile-store）：`getrandom::fill` 未变，两包 **RC=0**。
> ④ `signal-hook 0.3.18 → 0.4.6`（`infiltrator-platform`）：`consts` / `flag::register` /
> `iterator::Signals` 未变，**RC=0**。⑤ `rfd 0.17.2 → 0.18.0`（Iced + Slint）：
> `FileDialog` API 未变，两包 **RC=0**；MSRV 1.92 ≤ 1.100.1。
> ⑥ `tun2 3.1.8 → 4.0.0`（`infiltrator-android`）：这是全仓唯一跨 major 的单 crate 依赖；
> `Configuration::default()` / `raw_fd` / `close_fd_on_drop` / `create_as_async` 四个 API 未变，
> `cargo check -p infiltrator-android --target aarch64-linux-android` **RC=0**
> （NDK 29 的 `aarch64-linux-android21-clang` 在 PATH 上；此前的 `sccache: cannot find binary path`
> 是环境故障，归属为缺 NDK PATH，不是代码缺陷），host `--all-targets` **RC=0**。
> 同时把 `tun2proxy` 声明 `0.8.6 → 0.8.7`（lock 本来就是 0.8.7）。
> ⑦ `camino` 声明 `1.0.8 → 1.2.6`：lock 本来就是 1.2.6（caret 早已解析到最新），只对齐声明。
> 另外 `data-encoding 2.6` 与 `is_elevated 0.1` 的 caret 已分别解析到最新 `2.11.1` / `0.1.2`，
> 不构成落后，不改声明。
> **行为证据（L，本机）**：`cargo nextest run` 覆盖十二个受影响包
> （`mihomo-driver` / `mihomo-config` / `infiltrator-domain` / `infiltrator-core` /
> `infiltrator-desktop` / `infiltrator-platform` / `lurker-profile-store` /
> `infiltrator-profile-store` / `infiltrator-android` / `infiltrator-shared` /
> `infiltrator-iced` / `infiltrator-slint`）**2976/2976 通过，7 skipped**；
> `tun2 4.0.0` 落地后 `infiltrator-android` 再跑 **221/221 通过，2 skipped**——版本升级没有改变任何行为。
> **诚实边界**：Windows 目标只做了 `cargo check`（MinGW 目标），**没有 Windows 安装包产物**，
> 也没有在真实 Windows 上运行托盘/Job Object；按证据分层只能写「本地编译通过，产物未验证」。
> Gradle 未跑；`cargo deny` 未在本批复跑（版本变化不在已知通告范围内）。

## 12.100 0.70 Core 收口第一批（2条待统一批次销账；b279 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0703` | `Integrated` / P0 | 3 | `infiltrator-ports` + `infiltrator-shared` + `infiltrator-application`（新增格式中立 `StructuredDocumentCodecPort`，application 不再直接解析 YAML） | 无（`CORE-010A` 的 codec seam 复用，不重复造）  [release: 0.70] [surface: core] [class: feature] |
| `REL-0704` | `Integrated` / P1 | 2 | `infiltrator-domain` + `infiltrator-contract`（删除 `domain::proxy` 死岛 489 行与 `contract::proxies` 4 个零调用方法） | 无  [release: 0.70] [surface: core] [class: feature] |

**`REL-0704` 死岛删除（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：删除 `domain/src/proxy.rs`（416 行）、
> `proxy_observation.rs`（28 行）、`proxy_serialization.rs`（45 行）及 `lib.rs` 的三个 `pub mod`；
> 删除 `contract::proxies` 的 `mihomo_wire_type()`、`is_automated()`、`requires_healthcheck()`、
> `format_latency_standard()` 与只调用它们的自测；`ProxyGroupClassification` 类型本体保留，
> 三处 doc-comment 从「Mihomo 专属」改为「engine-wire 兼容」。
> 验收实测：`rg 'domain::proxy\b' crates/` = **0**，四个方法名各 **0** 命中；
> `cargo nextest run -p infiltrator-domain -p infiltrator-contract` **1276/1276 通过**。
> 诚实边界：本条是纯删除，没有新增行为；`REL-0704a/b/c` 的端口去 domain 泄漏与段解析器迁移仍未做。

**`REL-0703` application 不再直接解析 YAML（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：新增 `infiltrator-ports::structured_document_codec::
> StructuredDocumentCodecPort`（`decode(&[u8]) -> serde_json::Value` / `encode(&Value) -> Vec<u8>`），
> 默认实现 `infiltrator-shared::structured_document_codec::YamlJsonCodec` 用 `serde_yaml_ng`
> 做 YAML/JSON 解析与渲染；application 的 `GeneralOverrideApplication` 与 `BoaScriptEngine`
> 都改为持有这个端口，构造时默认注入 `YamlJsonCodec`，并提供 `with_codec` / `with_initial_collection_and_codec`
> 注入点。`serde_yaml_ng` 从 application 的 `[dependencies]` 移到 `[dev-dependencies]`（仅自测夹具使用）。
> 验收实测：`rg 'serde_yaml_ng' crates/infiltrator-application/src/ --glob '!*test*'` = **0**；
> `cargo nextest run -p infiltrator-application -p infiltrator-shared -p infiltrator-ports
> -p infiltrator-domain -p infiltrator-contract` **2080/2080 通过**；
> `cargo clippy` 同五包 `--all-targets -D warnings` **RC=0**；
> 下游六包（desktop / composition / iced / bevy-ui / slint / cli）`cargo check --all-targets` **RC=0**。
> 诚实边界：默认 codec 仍是 YAML/JSON（与现状等价），sing-box 的 JSON-only 文档尚未单独注入；
> 那是 `REL-0705c` 的 engine-scoped codec 选择，不在本条内偷做。

## 12.101 Sub-Store 与 MCP 的 0.70 不入裁决（1条待统一批次销账；b279 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0709` | `Integrated` / P2 | 2 | `infiltrator-contract` + L2 可选集成裁决文档（typed `Unsupported` 裁决 + nextest；0.70 不纳入 Sub-Store 与 MCP） | 无  [release: 0.70] [surface: core] [class: feature] |

**`REL-0709` 否定结论也是完整办结（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：先复核事实——`mcp` / `sub_store` 在 `crates/` 与
> `android/` 的生产代码 **0 命中**（排除 `lumen-source/` 参考归档件），没有隐藏的半成品入口。
> 裁决：**0.70 不纳入**。理由不是「没时间」，而是两者都缺**真正的 owner**——
> Sub-Store 需要 typed 订阅源契约、凭据模型与冲突/失败语义；MCP 是 agent/tool 协议，
> 不是代理核心能力，需要 typed tool/resource registry、权限与生命周期模型。
> **落地**：① 新契约模块 `infiltrator_contract::optional_integration`
> （`OptionalIntegration::{SubStore, Mcp}` + `OptionalIntegrationDecision::Unsupported { release, reason }`
> + 稳定 wire 名）；② 新 L2 文档 L2 可选集成裁决文档 记录裁决表、
> 「UI 不得私加半成品入口」与「将来纳入必须走 contract→port→application→composition→UI」；
> ③ 公共文档地图登记该入口；④ 两条 nextest 钉住「每个已知集成对 0.70 都是 typed `Unsupported`
> 且理由非空」与「wire 名不漂移」。
> **证据（L，本机）**：`cargo nextest run -p infiltrator-contract` **631/631 通过**；
> 生产代码 `rg -i 'sub-?store|\bmcp\b' crates/ android/ --glob '!**/lumen-source/**'
> --glob '!**/optional_integration.rs'` = **0 命中**；`doc-governance-guard --mode enforce` OK。
> **诚实边界**：本条只做裁决与 typed 记录，没有实现任何 Sub-Store/MCP 能力；
> 裁决是 **0.70 范围**的决定，不宣称永远不做。

## 12.102 Desktop sing-box 产品根接线（1条待统一批次销账；b279 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0705a` | `Integrated` / P0 | 3 | `infiltrator-desktop` + `infiltrator-composition`（outbound 端口、routing observer、Core-only command handler 装进 sing-box 产品根；能力矩阵申报 List/Select/GetRoutingIntent） | 无（`REL-0704` 已由 b279 收口）  [release: 0.70] [surface: host] [class: feature] |

**`REL-0705a` 接的是端口，不是假能力（3 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：只读审计先证实现状——sing-box provider 早已构造
> `SingBoxOutboundAdapter` + `SingBoxRoutingIntentAdapter`（`singbox_engine_backend_provider.rs:96-102`），
> 但 `SingBoxRuntime::compose_selected` 只装 capability/owner/transaction，产品根一个 `install_*` 都没有；
> `CoreApplication` 有 `outbound_port` 与 `command_handler` 槽位，**没有** routing 槽位；
> routing 由 `CommandApplication` 持有并与 surface 共享同一 adapter。
> **按事实收口**：① 在 sing-box capability provider 申报 `Outbound(List)`、`Outbound(Select)`、
> `ProxyControl(GetRoutingIntent)`（effective 仍由 `REL-0705b` 的 declaration/evidence 决定）；
> ② 新增 Desktop-local `desktop_core_command_application`——只装 Core capability gate、outbound、
> outbound UI preferences、routing observer 与 host capabilities，**不复用 Mihomo 的
> `desktop_command_application`**（那会要求假 `MihomoClient` / 假 host 服务）；
> ③ `compose_selected` 在 `bind_core` 后安装同一 `outbound_port`（失败走既有
> `discard_application_candidate` 清理），把 routing observer 传进 `DesktopCoreOwnerRuntime`，
> 并在所有 fallible 装配之后安装 command handler；④ `core_surface_pump` 从同一个 `CoreApplication`
> 取 outbound port 构造 `OutboundApplication`、把 routing observer 交给 surface reader，
> 避免「命令路径可用、界面仍显示 outbound unavailable」。
> **证据（L，本机）**：`cargo nextest run -p infiltrator-desktop` **300/300 通过**；
> `cargo clippy -p infiltrator-desktop --all-targets -- -D warnings` **RC=0**；
> 运行时测试新增断言 `application.outbound_port().is_some()` 与 routing observer 非空，
> 并继续验证 `StartCore`/`StopCore` 的真实状态机。
> **诚实边界**：本条**没有**让 `StartProxy`、`SetRoutingIntent`、rule-provider、geo 变成 Supported——
> Desktop 没有 VPN port，`StartProxy` 固定要求宿主 VPN 子命令；routing 写入在 sing-box adapter
> 仍是 typed `Unsupported`；生产 outbound 选择真正放行仍依赖 `REL-0705b` 的证据/声明/guard 变更。
> 未跑真实 sing-box 进程 smoke（属统一批次），未跑 Gradle/像素。

## 12.103 sing-box 操作级证据与声明/门禁收口（1条待统一批次销账；b280 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0705b` | `Integrated` / P0 | 2 | `packaging` + `scripts/quality` + `singbox-api` + `infiltrator-desktop`（真实二进制证据锁、4 条 supported declaration、guard 三方互证、Desktop Probe 申报） | 无（`REL-0705a` 已由 b279 收口）  [release: 0.70] [surface: host] [class: feature] |

**`REL-0705b` 把「代码有 adapter」升级成「产品证据可复跑」（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：先跑 `scripts/core-backend-smoke-singbox.sh --summary-file .evidence/b280-singbox-smoke-final.json`，得到 `outcome=proven`、`skipped=[]`、`defects=[]`。官方锁定归档与解出二进制 SHA-256 都是
> `cadbaded70a635d0c37bf52614d8e3116542243247211e0b441328595c62acb6`（v1.14.3）。driver 四项证明全部 `proven`：
> `api_handshake`（controller 回报 v1.14.3）、`node_speed_test`（DIRECT 实测 818 ms）、`traffic_dispatch`
> （32 B 经引擎自身 SOCKS5 到 loopback fixture）、`configuration_write`（selector 写入与恢复均读回）。
> 产品级 smoke 同时通过：原生 check/apply+读回、真实进程 start/readiness、outbound inventory/select+读回、
> routing observe 返回 `mode.rule`，routing write 返回 typed `Unsupported`。
>
> **证据锁只授权证明过的 scope**：`packaging/sing-box-evidence-assets.json` 的 `x86_64-unknown-linux-gnu` /
> v1.14.3 / revision 1 资产登记 `outbound.list`／`outbound.select`／`outbound.probe`／`routing.get_intent`；
> aarch64 Linux 与两个 Android 资产保持 `operations: []`。声明文件从 41 unsupported / 4 owner_managed 变为
> **4 supported / 37 unsupported / 4 owner_managed**，并删除了三条与代码相反的 reason（probe 并非 Unsupported；
> list/select/get_routing 已有产品组合与真实 target 证据）。
>
> **产品接线补最后一格**：Desktop sing-box capability provider 增加 `CoreOperation::Outbound(Probe)`；
> `composition_tests` 断言 List/Select/Probe/GetRoutingIntent 的 adapter 维度均为 `Supported`。
>
> **guard 从「一律拒绝」改为「三方互证」**：`adapter-operation-declarations-guard.py` 删除 sing-box 的
> supported/evidence_open 一刀切拒绝；4 条进入 `PRODUCTION_COMPOSED_SUPPORTED`；新增源码互证——
> `SingBoxCoreCapabilityProvider` 块必须申报四条、Core-only command application 必须保留
> `with_outbound`/`with_routing_intent_port`、runtime 必须安装该 handler、surface pump 必须消费同一
> `Core.outbound_port()`。planted 负例逐条删除任一接线都会失败，自测 **16/16**、enforce 0。
>
> **证据（L，本机）**：真实 smoke `outcome=proven`；`cargo nextest run -p singbox-api -p infiltrator-desktop`
> **304/304**；`cargo clippy -p singbox-api -p infiltrator-desktop --all-targets -- -D warnings` **RC=0**；
> 改动文件 `rustfmt --check` 0 偏差；两份 JSON 解析通过。
>
> **诚实边界**：证据只覆盖 Linux x86_64 / v1.14.3 / revision 1；Windows、macOS、aarch64 Linux 与 Android
> 没有 sing-box 操作证据，运行时会返回 `HostUnavailable`/`VersionUnavailable`。产品 smoke 不经过 GUI、
> 不建立 VPN；`StartProxy`、`SetRoutingIntent`、profile/config write、rule-provider、geo、connections
> 仍是 typed `Unsupported`。本批零像素、零 UI 布局、零 Gradle。**待统一批次**：全仓 nextest/clippy、
> 结构门动态全腿、cargo deny 与跨 target 产物证据。

## 12.104 sing-box 0.70 能力裁决与产品 profile codec（1条待统一批次销账；b281 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0705c1` | `Integrated` / P1 | 2 | `singbox-api` + `infiltrator-desktop` + `docs` + `scripts/quality`（rule-provider/proxy-provider/geo 的 0.70 否定裁决；Desktop sing-box `ProfileApplication` 装 engine codec） | 无（`REL-0705b` 已由 b280 收口）  [release: 0.70] [surface: host] [class: feature] |

**`REL-0705c1` 把「没实现」写成带发布范围的裁决，并把产品 profile binding 的 codec 一次装对（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：只读审计（Zeno）确认三件事——
> ① 锁定 sing-box v1.14.3 的 `/providers/rules`、`/providers/proxies` 是空壳（列表为空、按名 404、
> rule-provider PUT 只回 204 且无可观察事务），Geo 路由表没有更新端点；② Connections 上游有
> `GET /connections`、`DELETE /connections` 与 `/connections/{id}`，可以真实实现，不属于否定裁决；
> ③ Desktop 的 sing-box 两处 `ProfileApplication::new` 没有装 codec，Iced 又自建
> `profiles_for_mihomo`，两者叠加会让 sing-box profile 编辑落到 `CodecMissing`。
>
> **裁决落地**：`crates/singbox-api/adapter-operation-declarations.json` 的 5 个 provider 操作与
> `geo.update_databases` 改为带发布范围的 `Unsupported` reason（`0.70 does not include ...`），
> connection list/close 保持 `Unsupported` 但 reason 明确写「not yet implemented」与上游可用端点；
> L2 后端契约与 L3 sing-box API 文档记录同样的否定裁决与 connections 的
> 独立路径。guard 新增 `test_sing_box_0_70_scope_...`，钉住 provider/geo 必须以 `0.70 does not include`
> 开头，connections 必须保留「not yet implemented」，防止未来把裁决删成空话或把 connections 混进否定裁决。
>
> **codec 修复（底层先行）**：`SingBoxRuntime::compose_selected` 用
> `ProfileApplication::new(profile_store).with_document_codec(backend.configuration())`
> 构造产品 profile binding，`DesktopCoreOwnerRuntime` 持有并发布 `profiles()`；
> `composition.rs` 与 `product_switch.rs` 不再各自 `ProfileApplication::new`，统一消费
> `runtime.profiles()`。`desktop_runtime_starts_only_on_core_lifecycle_intent_and_reads_real_state`
> 新增断言：产品 binding 对 active sing-box 文档返回 `DocumentInspection::Inspected(_)` 而不是
> `CodecMissing`。同时把 `desktop_core_command_application` 从已接近行预算的 `composition.rs`
> 移到唯一使用它的 `singbox_runtime.rs`，`line-guard --mode enforce` 恢复 0 违规。
>
> **证据（L，本机）**：`cargo nextest run -p singbox-api -p infiltrator-desktop` **304/304**；
> 两包 `cargo clippy --all-targets -- -D warnings` **RC=0**；改动文件 `rustfmt --check` 0 偏差；
> `adapter-operation-declarations-guard` 自测 **17/17**、enforce 0；`line-guard` 0 违规；
> 两份 JSON 解析通过。
>
> **诚实边界**：本批只做否定裁决与 codec 修复，没有实现任何 provider/geo/connections 操作；
> connections 的真实适配拆到 `REL-0705c1a`，Iced 消费产品 binding 拆到 `REL-0705c2`。
> 零像素、零 UI 布局、零 Gradle；全仓 nextest/clippy、结构门动态全腿与 cargo deny 留统一批次。

## 12.105 sing-box 引擎资产升到 v1.14.7（1条待统一批次销账；b282 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0735` | `Integrated` / P0 | 2 | `packaging` + `singbox-driver` + `scripts/quality`（v1.14.3 → v1.14.7 四 target 重锁、smoke 重跑、声明/guard/docs 同步） | 无（`REL-0705b` 已由 b280 收口）  [release: 0.70] [surface: infra] [class: feature] |

**`REL-0735` 先换资产、再跑回执；没有新 smoke 不写 supported（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：GitHub Releases API 当日实测 `v1.14.7` 为 stable、immutable，
> 四个 target 的 asset id / SHA-256 逐条写入 `packaging/sing-box-evidence-assets.json`：
> linux-amd64-glibc `816862778` / `eb97a00e…`，linux-arm64-glibc `816862832` / `d90a103e…`，
> android-arm64 `816862629` / `e0d98172…`，android-amd64 `816862544` / `5a52cc25…`。
> `x86_64-unknown-linux-gnu` 仍只登记 b280 证明过的四条 operation；其他 target 保持 `operations: []`。
>
> **不再硬编码版本**：`scripts/core-backend-smoke-singbox.sh` 与 `scripts/core-backend-smoke-conformance.sh`
> 改为从证据锁的 `release.version` 取版本并要求 asset 版本与它相等；下次升版本只改 JSON，
> 不需要再改两个脚本。`backend_conformance_real.rs` 的 `SING_BOX_LOCKED_VERSION` 同步到 `v1.14.7`；
> `singbox-api` 的 capability 测试改为从同一 JSON 读锁定版本，避免测试自己保存第二份版本事实。
>
> **真实回执（不是旧回执改名）**：`scripts/core-backend-smoke-singbox.sh --summary-file
> .evidence/b282-singbox-1.14.7.json` 实测 `outcome=proven`、`skipped=[]`、`defects=[]`；
> 官方归档与解出二进制 SHA-256 均为 `eb97a00e144f930ab45d0012cc339a8d04e3a5177e5fa86f96b8fef1192b34ec`。
> driver 四项 `api_handshake`／`node_speed_test`（850 ms）／`traffic_dispatch`（32 B 经引擎自身 SOCKS5）／
> `configuration_write` 全部 `proven`；产品级 smoke 仍通过 check/apply+读回、start/readiness、
> outbound inventory/select+读回、routing observe 与 routing write typed `Unsupported`。
>
> **上游裁决仍成立**：v1.14.7 的 `provider.go` / `ruleprovider.go` 仍是空壳（列表空、按名 404、
> rule-provider PUT 只回 204），`server.go` 仍无 Geo 更新路由；0.70 的 provider/geo 否定裁决不变。
>
> **证据（L，本机）**：`cargo nextest run -p singbox-api` **4/4**；`cargo check -p infiltrator-core --tests`
> **RC=0**；`cargo clippy -p singbox-api --all-targets -D warnings` **RC=0**；改动文件 `rustfmt --check` 0；
> `adapter-operation-declarations-guard` 自测 **17/17**、enforce 0；两个 smoke 脚本 `bash -n` OK；
> 证据锁 JSON 解析通过。
>
> **诚实边界**：只重跑了 Linux x86_64 的真实 smoke；aarch64 Linux/Android 的新资产只有摘要锁定，
> 没有运行证据，运行时仍返回 `HostUnavailable`/`VersionUnavailable`。Windows/macOS 没有 sing-box
> 操作证据；零像素、零 UI 布局、零 Gradle。全仓 nextest/clippy、结构门动态全腿与 cargo deny 留统一批次。

## 12.106 Mihomo 引擎资产升到 v1.19.34（1条待统一批次销账；b283 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0736` | `Integrated` / P0 | 2 | `packaging` + `mihomo-api` + `scripts/quality`（v1.19.33 → v1.19.34 八 target 重锁、双版本 smoke 重跑、guard/夹具/可见文案同步） | 无（`REL-0735` 已由 b282 收口）  [release: 0.70] [surface: infra] [class: feature] |

**`REL-0736` 先重锁再跑双版本真实 smoke，并顺手修掉 b280 的 conformance 假期望（2 pt / `Integrated`）**：
> **2026-12-01 施工回执（L，本机）**：`packaging/mihomo-assets.json` 从 v1.19.33 升到 v1.19.34，
> 八个 target 的官方 archive 与解出 binary SHA-256 全部换新；`packaging/mihomo-evidence-assets.json`
> 保留 v1.19.18 历史证据，当前行换成 v1.19.34。`scripts/quality/mihomo-evidence-guard.py` 的精确双版本
> 集合、错误消息与 planted 负例同步；`core-backend-smoke-conformance.sh` 不再硬编码 v1.19.33，改为从
> 产品锁读当前版本。Rust 能力/一致性夹具与 Slint 可见文案同批迁移，Slint 只写「官方 Android 核心」，
> 版本仍由 owner 读回发布。
>
> **双版本真实回执**：`scripts/core-backend-smoke-mihomo.sh --summary-file
> .evidence/b283-mihomo-1.19.34.json` 实测 `outcome=proven`、`skipped=[]`、`defects=[]`；v1.19.34 二进制
> SHA-256 `e1140de751b2848973350edcf0ba32d37a1a8ea5833019d8eb6af67151ed4f7a`，v1.19.18
> `8ae1d3853544408f346775d409dadf12aef3fd86ac522a5cf344b22e1b6a3164`。两个版本 driver 四项全 proven；
> adapter、Geo、TUN、ApplyFeature、Rule.Trace、Profile transaction、订阅与 direct smoke 全部通过。
>
> **b280 遗留修复**：sing-box 的 `Outbound(List/Select/Probe)` 与 `GetRoutingIntent` 已 supported，
> 但共享 conformance fake/期望表仍按 Unsupported 断言；本批把 fake 的 probe 改为 `Measured`、新增
> sing-box 的 typed supported 集合，并修正 `ReadOnlyUnsupported` 对 routing read 的期望。
>
> **证据（L，本机）**：`cargo nextest -p mihomo-api` **53/53**；`cargo nextest -p infiltrator-core`
> **275/275**（4 skipped）；backend conformance **2/2**；`mihomo-evidence-guard` 自测 **11/11** + enforce 0；
> `android-mihomo-assets-guard` findings=0；`i18n-guard` total=0；`mihomo-api` clippy `-D warnings` RC=0。
>
> **诚实边界**：真实运行只覆盖 Linux x86_64；Linux aarch64、Android、Windows、macOS 只有官方摘要锁定，
> 没有运行回执。Slint 可见文字变化尚未重采像素，归 `REL-0710`；全仓 nextest/clippy、结构门、cargo deny
> 与 Gradle 留统一批次。

## 12.107 0.70 表外依赖族收口（5条待统一批次销账；b284 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0737` | `Integrated` / P1 | 1 | `android/bevy-host/driver`（独立 lock 的 `blake3` 与 `wgpu/naga` 全族） | 无  [release: 0.70] [surface: android] [class: feature] |
| `REL-0738` | `Integrated` / P1 | 1 | `android/toolchain.properties` + `scripts`（Temurin JDK 21 新补丁、目录、URL、SHA-256） | 无  [release: 0.70] [surface: android] [class: feature] |
| `REL-0739` | `Integrated` / P1 | 3 | `android/toolchain.properties` + `scripts` + Gradle（NDK 30 / cmdline-tools 23 兼容探针） | `REL-0738`（同一 JDK 实跑）  [release: 0.70] [surface: android] [class: feature] |
| `REL-0740` | `Integrated` / P1 | 1 | `.github/workflows` + `scripts/ci-python-requirements.txt`（Python 3.15.2、numpy/Pillow、setup-gradle v6.4.1） | 无  [release: 0.70] [surface: infra] [class: feature] |
| `REL-0741` | `Integrated` / P1 | 2 | `vendor` + 第三方声明文件 + `scripts/quality/android-mihomo-assets-guard.py`（缓存不入库、通知与守卫同源） | `REL-0736`（Mihomo 当前版本）  [release: 0.70] [surface: android] [class: feature] |

**`b284` 五族分别施工、集中验收，所有表外依赖清零（8 pt / `Integrated`）**：
> **L/D 回执（2026-12-01）**：
> ① `REL-0737`：独立 lock 的 `blake3` 升到 `1.8.9`，`wgpu/wgpu-core/wgpu-hal/wgpu-types/naga/naga-types/
> wgpu-core-deps-*/wgpu-naga-bridge` 全族统一 `30.0.2`；`cargo metadata --locked` OK，
> `cargo check --locked --target aarch64-linux-android` 与 `x86_64-linux-android` 均 RC=0（NDK 29 下编译）。
> ② `REL-0738`：Temurin `21.0.13.1+2` 官方 archive SHA-256
> `bb8a93f9ae6e7a693b2b721e85dbeff26ae1a77447985a8d7afcdd9c7cf6222e`；bootstrap 四键与下载校验同步；
> `JAVA_HOME` 指向新 JDK 时 `android-toolchain.py check` 全绿，Gradle
> `:app:testComposeDebugUnitTest :app:ktlintCheck :app:detekt` BUILD SUCCESSFUL，JVM XML **1256 tests / 0 failures / 0 errors**。
> ③ `REL-0739`：NDK `30.0.16248370` 与 cmdline-tools `23.0`（`16111833`）安装并同步；`android-toolchain.py check` 全绿；
> `:app:assembleComposeDebug` 在 AGP 9.3.3 / JDK 21.0.13.1+2 / NDK 30 下 BUILD SUCCESSFUL，
> universal debug APK SHA-256 `47dbc1bc5b4641834b0ee9cb6e73ee2258fbdd49b78a22dcb9d4f85bb45c7888`。
> ④ `REL-0740`：所有 workflow 的 Python 固定为 `3.15.2`；requirements 锁 `numpy==2.5.5` / `Pillow==13.0.0`；
> `gradle/actions/setup-gradle@v6.4.1`；`ci-dependencies-guard` 自测 **10/10** + enforce 0，workflow YAML 解析通过。
> ⑤ `REL-0741`：三个旧 vendor 二进制从版本库移除（保留可重建的本地缓存语义），通知改为 v1.19.34 的
> “按官方 hash 下载、不入库”；`android-mihomo-assets-guard` 自测 **6/6**，当前工作树 findings=0，
> `license-guard` version-drift=0，`doc-governance` OK。
>
> **诚实边界**：JDK/NDK 实跑只覆盖 Linux x86_64 宿主与 Compose debug APK；没有三 flavor release、
> Windows/macOS 或真机回执；不新增任何 `[patch]`、不手改 vendor 二进制。全仓 nextest/clippy、结构门动态全腿
> 与 cargo deny 留统一批次。

## 12.108 0.70 三表面 `ready` 像素引用重导（1条待统一批次销账；b285-A 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0729` | `Integrated` / P0 | 2 | `scripts/parity`（`manifest_references.py`、`export_manifest_references.py`、`cross_surface_manifest.tsv`）+ `scripts/quality/parity-reference-guard.py` + 结构门 | `REL-0701`（已由 b276 收口）  [release: 0.70] [surface: infra] [class: feature] |

**`b285-A` 把 103 个 `ready` 的像素引用从「历史摘要」改为「当前 corpus manifest 的双视口精确摘要」（2 pt / `Integrated`）**：
> **L 回执（2026-12-01）**：
> ① **真正找到的问题**：103 个 `ready` 格对当前三份 `.evidence/corpora/*/manifest.tsv` 的
> standard/compact 引用**全部零命中**（204 个摘要不匹配，2 个视口行不存在）。引用不是局部漂移，
> 而是整批落在旧发布批的摘要上；`visual_receipts.py` 仍要求 PNG 字节，所以本次只修索引，不伪造像素验证。
> ② **收口方式**：新增 `manifest_references.py` 作为 citation 的唯一解析/渲染 owner，新增
> `export_manifest_references.py` 从 `corpus_layout.py` 指向的 manifest 重导每个 `ready` 格；
> 两个视口都 `status=ok` 才写 full SHA-256 citation，缺任一行则降级 `implemented` 并写明缺哪个视口。
> 本次重写 102 格，仅 `iced/shell-keyboard-focus` 因 manifest 缺双视口行降级；Iced **57→56**、
> Bevy **44→44**、Slint **2→2**，总计 **103→102**。导出器二次运行 `changed_rows=0`。
> ③ **门禁（L）**：新增 `parity-reference-guard.py`（self-test **5/5**，enforce `cells=180 ready=102 findings=0`），
> 反向用 HEAD manifest 实测报 **103 findings**，证明过期引用会被咬；结构门静态检查 **231 腿 findings=0**；
> `scripts/parity` Python 全量 **81/81**。
> ④ **诚实边界**：本机 `.evidence/corpora/*/` 仍无 PNG 字节，`visual_receipts.py` 仍不能通过；
> 这只恢复「引用↔tracked manifest」一致性，不替代 `REL-0710/0711/0712` 的真实重采与交互像素差。

## 12.109 0.70 sing-box Connections 真实适配（1条待统一批次销账；b285-B 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0705c1a` | `Integrated` / P1 | 5 | `singbox-api`（产品 scope/revision ConnectionPort + wire DTO）+ `singbox-driver`（neutral Clash `DELETE` primitive）+ `infiltrator-desktop`（条件装配 + capability/evidence 门）+ `packaging/sing-box-evidence-assets.json` + `adapter-operation-declarations-guard.py` | `REL-0705b`（已由 b280 收口）  [release: 0.70] [surface: host] [class: feature] |

**`b285-B` 先把 adapter 放对 crate，再用锁定 v1.14.7 真实二进制证明 list/close/close-all（5 pt / `Integrated`）**：
> **L 回执（2026-12-01）**：
> ① **真正找到的两个问题**：**其一**，Desktop 的 `core_owner_runtime` 已在 `Capabilities` 里宣称
> `Connections`，但 `connection_port()` 返回 `UnsupportedConnectionPort`——能力事实与端口事实相反。
> **其二**，Connections adapter 最初被放进 neutral `singbox-driver` 并引入 `infiltrator-contract/domain/ports`，
> 这会破坏七个 publishable neutral crate 的依赖方向与发布顺序；审计后迁到产品侧 `singbox-api`，
> neutral driver 只保留 `GET`/`PUT`/`DELETE` Clash 传输 primitive。
> ② **按事实收口**：`singbox-api::connection::SingBoxConnectionPort` 持有专用 wire DTO（sing-box
> `upload`/`download` 映射共享 `Connection.upload`/`download`，不推断缺失计数）、scope/version 围栏、
> identity-set revision、close-one/close-all 与 post-delete readback；Desktop 只在 capability provider
> 对 `Connection(List)`/`Connection(Close)` 都给出 `Supported` 时构造并安装该端口，否则 command 与
> surface pump 都不接 Connections（`HostRuntime::connection_port` 回 `UnsupportedConnectionPort`）。
> ③ **真实冒烟（L）**：`singbox_real_process_smoke` 起真实 SOCKS 流量，证明
> `connection.list` / `connection.close` / `connections.close_all`；锁定二进制
> SHA-256 `80d64d7682effecf1d8ed990a817adf1569f52709d1de501024fc5633e26e6ed`，
> 全量 summary `outcome=proven`，`skipped=[]`、`defects=[]`。证据锁只在 `x86_64-unknown-linux-gnu`
> 的 v1.14.7 / adapter revision 1 登记 `connection.list` 与 `connection.close`。
> ④ **证据（L）**：`singbox-api + singbox-driver + infiltrator-desktop` nextest **317/317**、
> `infiltrator-core` **275/275**（4 skipped）、四个受影响包 clippy `--all-targets -D warnings` RC=0、
> `rustfmt --check` 0；`adapter-operation-declarations-guard` self-test PASS + enforce 0；
> `lurker-neutrality-guard` self-test/enforce OK；`core-boundary-guard` violations=0；
> 真实进程证据 guard self-test/enforce OK。
> ⑤ **诚实边界**：证据只覆盖 Linux x86_64 / v1.14.7 / revision 1；aarch64 Linux、Android、Windows、macOS
> 没有 Connections 运行回执，能力矩阵按证据锁返回 `HostUnavailable`/`VersionUnavailable`；
> `ConnectionPort::stream` 仍是 typed default unsupported，当前表面用 scoped polling；
> 全仓 nextest/clippy、结构门动态全腿、cargo deny、Gradle 与三 flavor 产物留统一验证批次。

## 12.110 Iced 迁到产品 profile binding（1条待统一批次销账；b286 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0705c2` | `Integrated` / P1 | 3 | `infiltrator-desktop`（`ProfileBinding::{Bound,Unavailable}` + session `profiles()`）+ `infiltrator-iced`（`AdminSharedRuntime::profiles()`、`AppState::profiles()`、startup/17 处产品调用点迁移） | `REL-0705c1`（已由 b281 收口）  [release: 0.70] [surface: iced] [class: feature] |

**`b286` 把 Iced 从「自己重建 Mihomo profile application」迁到「消费当前产品会话的 engine-scoped binding」（3 pt / `Integrated`）**：
> **L 回执（2026-12-01）**：
> ① **真正找到的问题**：Iced 的 17 个生产调用点仍用 `config_manager()` + `profiles_for_mihomo` 自建
> Mihomo codec，绕开 `DesktopProductSessionBinding.profiles`；启动任务还在 `AppState::new()` 里、
> 早于 `attach_desktop_product_session()`，因此切换 sing-box 后 profile 编辑仍可能落到 Mihomo codec；
> session 不可用时也没有 typed 读回，只能各自回退到磁盘。
> ② **收口方式**：`DesktopProductSessionHandle::profiles()` 发布 typed
> `ProfileBinding::{Bound(ProfileApplication), Unavailable(Failure)}`；`AdminSharedRuntime::profiles()` 与
> `AppState::profiles()` 只读同一 session；`attach_desktop_product_session()` 先绑定会话再返回
> `Message::LoadProfiles` 任务，`AppState::new()` 不再读 profile 磁盘；17 个产品调用点全部改为消费 binding，
> admin/startup/engine-switch/recovery 共用同一刷新路径。UI 不新增私有 profile 状态或 YAML helper。
> ③ **证据（L）**：`cargo nextest run -p infiltrator-iced -p infiltrator-desktop` **896/896**；
> `cargo clippy -p infiltrator-iced -p infiltrator-desktop --all-targets -- -D warnings` 通过；
> `cargo fmt --all -- --check` 0；生产零命中
> `rg 'profiles_for_mihomo' crates/infiltrator-iced/src --glob '!**/demo/**' --glob '!**/tests/**'` = 0。
> 新增四条 profile-binding 测试：bound session、unavailable session、engine switch 刷新、recovery 刷新。
> 同批把 Windows-only `is_elevated` 移到 target 依赖，消除 Linux 上的 unused-dependency 警告。
> ④ **诚实边界**：demo/capture 仍可用 `profiles_for_mihomo` 造 fixture；测试内仍有 `#[cfg(test)]`
> `config_manager` 夹具，生产 handler 不可达；零页面布局、零像素；全仓 nextest/clippy、结构门动态全腿、
> cargo deny 与 Gradle 留统一验证批次。

## 12.111 端口 profile section DTO 收归 contract（1条待统一批次销账；b288 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704a` | `Integrated` / P1 | 5 | `infiltrator-contract::profile_configuration`（canonical DTO）+ `infiltrator-ports` 四个泄漏文件 + `infiltrator-domain` 去重 + `mihomo-config`/`singbox-config`/test-support/application/composition/desktop 接线 + `core-boundary-guard.py` | 无（`REL-0704` 已由 b279 收口）  [release: 0.70] [surface: host] [class: feature] |

**`b288` 把 DNS/Fake-IP/TUN/Sniffer/Rule/Provider section DTO 收归 contract，并清掉 ports 的六类 domain YAML import（5 pt / `Integrated`）**：
> **L 回执（2026-12-01）**：
> ① **真正找到的问题**：`infiltrator-ports` 的 `profile_document_codec.rs`、`runtime_configuration.rs`、
> `rule_tracer.rs`、`rule_provider_cache.rs` 直接把 `domain::{dns,fake_ip,tun,sniffer,rules,proxy_providers}`
> 的 YAML 段类型当端口词汇；domain 同时保留同名 DTO，contract 又有第三份 sniffer 定义，形成多真源。
> ② **收口方式**：canonical `DnsConfiguration/DnsPatch`、`FakeIpConfiguration/FakeIpPatch`、
> `TunProfileConfiguration/TunProfilePatch`、`SnifferConfiguration/SnifferConfigurationPatch`、
> provider section 与 `RuleProviderDeclaration` 全部归 `infiltrator-contract::profile_configuration`；
> `RuleDefinition` 继续是唯一 rule-line DTO。domain 删除重复 `pub struct`，只留临时 `pub use` 兼容别名；
> ports 的四个文件改用 contract DTO；test-support、application、composition、desktop 同批接线；
> `mihomo-config` 保持私有 YAML wire，`singbox-config` 继续 typed `Unsupported`。
> ③ **顺手修掉 b280 的真实遗留**：contract 的 `adapter_operation_declaration_tests` 仍断言 sing-box
> `outbound.list` unsupported、Mihomo 版本 v1.19.33，和当前证据锁（v1.19.34 + outbound/routing/connections）
> 不一致，实测 3 条失败；已改为当前声明/证据集合，并新增 sing-box version-required 的 `VersionUnavailable` 断言。
> ④ **证据（L）**：`infiltrator-contract` **634/634**、`infiltrator-domain` **647/647**、
> `infiltrator-ports + mihomo-config + singbox-config + infiltrator-test-support` **267/267**（合计 **914/914**）；
> `cargo check -p infiltrator-application -p infiltrator-composition -p infiltrator-desktop --all-targets` 通过；
> 六个受影响包 clippy `--all-targets -D warnings` 通过；`cargo fmt --all -- --check` 0；
> `core-boundary-guard` self-test PASS + enforce 0；`line-guard` 0 违规（新增 profile-binding 测试已移出
> `product.rs` 的 800 行预算）。
> ⑤ **诚实边界**：`infiltrator-ports` 仍保留 `infiltrator-domain` 依赖，因为 settings/profile/snapshot/
> runtime/backup/script 等模块仍合法使用 domain value；完整去 domain 依赖是更大的独立切片，本批不声称
> 整个 crate 已去 domain。零 UI 布局、零像素、零 Gradle；全仓 nextest/clippy、结构门动态全腿、cargo deny
> 与三 flavor release 留统一验证批次。

## 12.112 Iced Fake-IP/TUN 直写迁到 typed profile configuration（1条待统一批次销账；b289 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704b0` | `Integrated` / P1 | 1 | infiltrator-contract + infiltrator-application + infiltrator-iced（`ProfileConfigurationUpdate::{FakeIp,Tun}`、revision-bound observed readback、Core owner commit、Iced typed intent） | `REL-0704a`（过去佛 §12.111）  [release: 0.70] [surface: iced] [class: feature] |

**`b289` 把 Iced 的两处 Fake-IP/TUN YAML 直写改为 typed `ApplyProfileConfiguration`（1 pt / `Integrated`）**：
> **L 回执（2026-12-01）**：
> ① **真正找到的问题**：`update/core/dns_config.rs` 与 `update/core/tun_config.rs` 仍直接调用
> `apply_fake_ip_patch_to_yaml` / `apply_tun_patch_to_yaml`，绕开 contract/application 的 typed profile
> 配置入口；同时 advanced bundle 只带 JSON 字符串，没有源 revision，无法证明保存的是载入时那份文档。
> ② **收口方式**：contract `ProfileConfigurationUpdate` 增加 canonical `FakeIp(FakeIpPatch)` 与
> `Tun(TunProfilePatch)`；application 新增 `ObservedConfiguration<T>` / `ObservedAdvancedConfigs` 与
> `load_*_observed()`，用同一个 active workspace 发布 identity；`apply_profile_configuration_request_with_runtime`
> 在 Core owner 上走原生 apply、停止/失败时显式 store-for-next-start，离线时显式 offline store；
> command dispatch 对 TUN 选择 `AlwaysRestart`、其余选择 `PreferReload`。Iced 的 advanced loader 保存
> identity，Refresh 消息携带 identity，Fake-IP/TUN 保存只调用 `save_profile_configuration_task`，
> 无 identity 或命令服务时 typed fail closed。
> ③ **证据（L）**：`infiltrator-application + infiltrator-iced` nextest **1281/1281**；
> `infiltrator-contract + infiltrator-application + infiltrator-iced` clippy `--all-targets -D warnings`
> RC=0；生产 `rg 'apply_fake_ip_patch_to_yaml|apply_tun_patch_to_yaml' crates/infiltrator-iced/src`
> 零命中（测试夹具除外）；新增 command 用例覆盖 Fake-IP/TUN typed section 与读回。
> ④ **诚实边界**：零页面布局、零像素、零 Gradle；全仓 nextest/clippy、结构门动态全腿、cargo deny
> 与三 flavor release 留统一验证批次；`REL-0704b` 的 parser 删除仍受本条的 D2 前置解锁，但尚未施工。

## 12.113 iOS 0.70 正式裁决（1条待统一批次销账；b290 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0720` | `Integrated` / P2 | 2 | crates/infiltrator-ios + 平台矩阵 + GAP-3.2 | `GAP-3.2`（裁决不替代目标构建）  [release: 0.70] [surface: mixed] [class: feature] |

**`b290` 把 iOS 从“待裁决”收敛为 0.70 的明确排除项（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：仓库有 626 行 iOS host seam，但平台矩阵四格全 `Unsupported`，没有 Apple target、应用包或 NetworkExtension；`GAP-3.2` 仍只写“依赖 Apple target 解禁”，没有说明 0.70 是否承诺交付，读者会把它误读成“在计划中”。
> ② **裁决**：0.70 不交付 iOS 产品载体；保留既有 Rust host seam。未来采用独立 UI app + `NEPacketTunnelProvider` extension，`IosBridge` 只承载跨进程命令/读回；缺 `ProfileStore`/`SettingsStore`/备份恢复/命令 ingress/`SurfaceSnapshot`/VPN/TUN 产品组合。平台矩阵新增 “iOS 0.70 裁决” 段，`GAP-3.2` 的当前证据行同步写明 0.70 不伪装为在计划中。
> ③ **证据（L）**：平台矩阵裁决段与 iOS 行一致；`GAP-3.2` 仍在斗战胜佛并保留解锁条件；`doc-governance`、`todo-status-freshness` 与 `todo-points-census` 通过。零 Rust、零 Apple target、零包产物。
> ④ **诚实边界**：这是 0.70 范围裁决，不是 iOS 目标构建或 NetworkExtension 回执；真机/签名/包结构仍归 `GAP-3.2`。

## 12.71 Iced 流量页的审计范围与维度接真交付（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `TRAFFICAUDIT-001` | `Integrated` / P1（b194 域片 + b195 全链接真，待统一批次办结） | 3 | infiltrator-domain（`traffic_audit.rs` 的桶与窗口归约）+ infiltrator-application（`traffic_audit_application.rs` 的喂数与读回）+ infiltrator-presentation（`traffic_audit_options.rs` 的范围/维度词表）+ infiltrator-iced（`state/traffic.rs`、`view/runtime/traffic.rs`） | 无（域 owner 已存在，本批已把喂数、读回与两个控件一次接真）  [release: 0.70] [surface: iced] [class: feature] |

**`TRAFFICAUDIT-001` 流量页的两个控件是死的，而事实 owner 在域层从未被喂（b192 实测立项，b194 域片落地，b195 接真）**：
① **域层已有完整 owner**：`crates/infiltrator-domain/src/traffic_audit.rs` 提供 `TrafficAuditAccumulator` 与 `top_processes_by_traffic` / `top_nodes_by_traffic` / `top_groups_by_traffic` / `top_domains_by_traffic` / `top_countries_by_traffic`、`get_process_hourly_series` / `get_node_daily_series` / `get_domain_hourly_series`、`bypass_vs_proxied_ratio` 等 typed 事实。
② **它没有任何消费者**（立项时实测）：全仓搜索 `TrafficAuditAccumulator`（排除 domain crate 自身）**0 处**——四个表面都没有实例化过它。b195 已把它接成 Iced 的审计卡唯一事实源。
③ **Iced 视图曾自己折了一份，业务逻辑沉淀在视图里**：`view/runtime/traffic.rs` 把 `TrafficDimension` 枚举声明在视图内，并用 5 个私有函数 `compute_host_rankings` / `compute_device_rankings` / `compute_proxy_rankings` / `compute_process_rankings` / `compute_dimension_rankings` 直接读 `state.diag.connections` 折叠排名——同一事实两份真源。b195 已把这 5 个函数、视图内的 `TrafficDimension` 与 `HostTrafficRank` 全部删除。
④ **后果是用户可见的两个死控件**：`segmented_control(&time_range_labels, 0, |_| Message::Noop)`（1h/24h/7d/30d）与 `segmented_control(&dim_labels, 0, |_| Message::Noop)`（Domains/Devices/Proxies/Processes），两者都画出「选中」态却对任何点击都回 `Noop`；b192 的守卫把这两处作为唯一两个真实位点登记进只减台账。b195 后台账已清空（`registered=0`）。
⑤ **收口顺序（自底向上，不做第二种真源）**：先喂域 owner，再由 presentation 投影，最后由 Iced 删 fold 并把控件接真——三步已在 b194（域：桶/窗口/增量）+ b195（application 喂数与读回 + presentation 词表 + Iced 接真）内完成。
⑥ **验收**：
   - `grep -rn "compute_.*_rankings" crates/infiltrator-iced` → **0**；`grep -rn "|_| Message::Noop" crates/infiltrator-iced/src/view` → **0**（实测）。
   - `iced-dead-input-guard.py --mode enforce` → **findings=0 registered=0**，`--self-test` PASS（两条死控件已消失，守卫报台账陈旧并已用 `--update-inventory` 清空）。
   - 四维度 × 四时间范围在 domain/application 有覆盖：domain nextest **631/631**（新增 6 条：窗口分层/整流量系列/细粒度裁剪/清空）、application nextest **675/675**（新增 5 条：喂数映射、未上报设备不归属、零增量不记账、读回只答被问的窗口、端到端增量）、presentation 词表 3 条、Iced **634/634**（选区移动与窗口裁剪）。
   - 像素：**两个控件在同一页的不同选中态下有真实像素回执**——捕获装置新增第 8 列 `traffic_audit`（`<range>:<dimension>`，走与控件同一条生产消息路径），发布语料新增 `runtime-traffic-audit-standard` 与 `runtime-traffic-audit-compact`（`30d:process`）两帧；同场景同窗口的 `24h:host` 与 `30d:process` 诊断对实测 **131,853 像素**不同（差异盒 `(280,104)-(1126,740)`），且两帧本身已在 186 帧发布批次里被判定器判过。
   - 发布批的 **29 帧 PNG** 与 HEAD 不同，已逐像素归因而不是记作「只加了两帧」：差异全在 runtime 页身（`x∈[280,1125]`、`y∈[79,740]`），是圆角边框、徽标、字形边缘的 8-bit 抗锯齿（单帧 21,721 px、通道差绝大多数 ≤4），侧栏/页脚/标题栏逐字节不变。根因是 `AlignSection` 的 `target = (translation.y + (section.y - clip.y)).clamp(0, max_offset)` 依赖第三张卡高度；b195 把速率卡的 4 个范围 pill 移进新审计卡并换成窗口分桶条 + 排名行，内容总高改变后 `connections` / `logs` / 测速详情等帧整体滚到不同小数 y，全页 AA 换相。四次复采排除抖动与环境：同二进制两次逐字节相同、`RUSTICL_ENABLE` unset 后相同、只回退 `traffic.rs` 到 HEAD 即回 HEAD 字节、HEAD 只加零高度 `Space` 仍与 HEAD 相同；两次半回退实验因 sccache 给了错位二进制已用 `cargo clean -p` + binary sha 复核撤回，源码与备份 `diff -rq` 全等。归属是本批控件树的可复现可见身份变化，不是判定器漏洞，也不声称 29 帧各有新业务。

**待验证范围**：
- 单元（本机可复跑）：domain 631/631、application 675/675、presentation（含 `traffic_audit_options` 3 条）、`infiltrator-iced --features capture-tools` 634/634。
- 守卫（本机可复跑）：`iced-dead-input-guard --self-test` PASS / `--mode enforce` 0/0、`iced-sidebar-nav-guard` 0、`import`/`line`/`typed-state` 0、`generate_unified_matrix.py --check`（iced+slint）逐行一致、`python3 -m unittest discover -s scripts/quality/tests` **367/367 OK**。
- 像素（本机可复跑）：Iced 发布批 `20261111T015000Z_ac6d8f958d10_dirty_353763`（**186/186**，453s）、`space_utilization --surface iced --enforce` **violations=0**、`receipt-freshness 0`；Slint 批 `20261110T220049Z_7c92aaf890f3_dirty_2457766` 199 帧 violations=0 逐字不变。
- 统一批次：本文件 §0.1 的 b206 结果已更新；全仓测试/Clippy/fmt 通过，但结构门别名与跨表面产品回执仍未收口，本条保持 `Integrated`。
- 诚实边界：控件的**点击**本身不进像素回执（捕获台架按设计不投指针），像素证据来自同一条生产消息路径的选区行；Slint 与 Bevy 表面尚未消费这份读回，其审计页由各自条目收口；`FLAGART-001`（Iced/Bevy 旗面依赖平台 emoji 字形）与本条无关。
- 诚实边界（发布范围）：186 帧发布批 `20261111T015000Z_ac6d8f958d10_dirty_353763` 的 binary sha256 `af62c849…` 与本条源码一致；29 帧 AA 变化随 b195 的 runtime 控件树重排，需在统一批次连同全仓门一起复核，不得把它写成「只有两张新回执变化」或「判定器/环境缺陷」。

**证据身份**：domain 631/631、application 675/675、presentation 3 条、iced 634/634、dead-input 0/0、quality 脚本单测 367/367、发布批 `20261111T015000Z_ac6d8f958d10_dirty_353763`（186/186）、诊断对 `20261111T012325Z_..._191669` / `20261111T012342Z_..._192980`（131,853 px）。

## 12.72 Slint 标准控件回执不再随宿主主题翻转（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SLINT-022` | `Integrated` / P1（b181 实测立项、b196 交付，待统一批次办结） | 2 | `crates/infiltrator-slint/ui/lumen-app.slint`（明暗通道）+ Slint 供应商补丁说明 + `scripts/quality/slint-theme-channel-guard.py` | `SLINT-021`（同一条明暗事实）  [release: 0.70] [surface: slint] [class: feature] |

**`SLINT-022` 标准控件的滚动条墨色不再读平台（b181 实测立项，b196 收口，2 pt / P1 / `Integrated`）**：
① **真根因是第二条明暗通道，不是「Slint 没有写入口」**：b181 只把 vendored `@material` 的 `MaterialPalette.scheme` / `Elevation.dark` 收归 `application-dark-mode`；页面 `app_body.slint` 用的却是 `std-widgets.slint` 的 `ScrollView`，其 1px 句柄描边读内置 material style 的 `MaterialPalette.border`，而该 style 的 `MaterialPalette.color-scheme` 默认来自 `ColorSchemeSelector.color-scheme = SlintInternal.color-scheme`（进程级平台方案）。`std-widgets` 导出的 `Palette.color-scheme` 是 `in-out` 全局，因此 b181 记录的「Slint 1.18 未公开应用侧写入口」被本批实测推翻；不是要自建滚动条或给台架加布尔，而是把同一条已裁决事实喂进第二个消费者。
② **修在唯一 owner**：`ui/lumen-app.slint` 显式 `import { Palette as StdPalette } from "std-widgets.slint"`，并在根窗口写 `LumenTheme.dark-mode` 与 `MaterialPalette.application-dark-mode` 的**同两处**（`init` 与 `update-color-scheme()`）同笔写 `StdPalette.color-scheme = root.application-dark-mode ? ColorScheme.dark : ColorScheme.light`。`MaterialPalette.color-scheme` 仍保留为平台观测，只由 `platform-dark-mode`（偏好为 `system` 时）合法读取，不引入第二种真源。
③ **机器不变量**：`slint-theme-channel-guard.py` 从 6 项 planted 扩到 **8/8**，新增 `STD_CHANNEL_WRITE` 判据——`StdPalette.color-scheme` 写点数必须等于 `LumenTheme.dark-mode` 写点数、每个写表达式必须读 `application-dark-mode`；两条新负例分别把标准控件通道删掉、钉死成 `ColorScheme.dark`，实测都会咬。原「写点不喂 Material」负例同步改成同时删两个通道，保持它的原始语义。
④ **真实像素验收（两种宿主主题）**：`gsettings set org.gnome.desktop.interface color-scheme prefer-light` 下诊断批 `20261111T030014Z_bce353de8462_dirty_813495`，`prefer-dark` 下诊断批 `20261111T030327Z_bce353de8462_dirty_837205`，同一 `proxies-dark` 帧两次 `image.png` **sha256 同为 `e43974c613e4…`、全帧与右缘 2px 带差异均为 0 px**；宿主设置随后恢复 `prefer-light`。修复后的 light 宿主诊断帧又与已发布 `proxies-dark.png` 逐字节相同，说明现存发布语料本来就是 light 宿主状态，本批把「碰巧一致」变成结构保证，因此 **199 帧无需重采、零像素变更、`receipt-freshness 0`**。
⑤ **证据（L）**：`cargo check -p infiltrator-slint --features capture-tools` exit 0、`slint-syntax-guard` 100% PASS、`slint-dead-input` findings=0 / allowed=8、`slint-source-import-guard` 718 files / 36 patched / 8,726,178 bytes、`slint-theme-channel-guard --mode enforce` findings=0 且 `--self-test` **8/8**、两宿主诊断帧逐字节相同、`space_utilization --enforce` 199 帧 violations=0。
⑥ **诚实边界**：A/B 只在同一台机器、同一私有 KWin/niri 台架上切换宿主明暗设置；未覆盖 Wayland/Qt/其它桌面环境对 `SlintInternal.color-scheme` 的写入差异，也不声称标准控件的所有颜色都归应用主题（这里只裁决滚动条描边所依赖的 `color-scheme` 选择）。全仓 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py` 仍待统一批次；另一会话未提交的 Bevy 像素仍是全仓身份门唯一红腿。

**待验证范围**：
- 本机可复跑：`slint-theme-channel-guard --self-test`（8/8）与 `--mode enforce`（0）、`cargo check -p infiltrator-slint --features capture-tools`、`slint-syntax-guard`、`slint-source-import-guard`、两宿主诊断批的 PNG sha256 与右缘 2px 带比对、`space_utilization --enforce` 199 帧 0 违规、`receipt-freshness 0`。
- 统一批次：本文件 §0.1 的 b206 结果已更新；全仓测试/Clippy/fmt 通过，但结构门别名与跨表面产品回执仍未收口，本条保持 `Integrated`。
- 诚实边界：本批不重采、不改任何 PNG / manifest；`Integrated` 不等于办结，统一验证通过后登记 archived points。

**证据身份**：`slint-theme-channel-guard --self-test 8/8`、`cargo check --features capture-tools` exit 0、诊断批 `20261111T030014Z_..._813495`（light 宿主）与 `20261111T030327Z_..._837205`（dark 宿主）的 `proxies-dark/image.png` sha256 `e43974c613e4…` 相同、发布帧 `proxies-dark.png` 与 light 宿主诊断帧逐字节相同。

## 12.73 Slint 侧栏标签截断成为共享 typed 事实（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `FLPARITY-048` | `Integrated` / P2（b176 立项、b197 交付，待统一批次办结） | 1 | `crates/infiltrator-contract/src/sidebar_label.rs` + `crates/infiltrator-presentation/src/sidebar_label_projection.rs` + `crates/infiltrator-slint/src/lumen_projection.rs` + `ui/components/{models,sidebar}.slint` + FlClash 桌面参照基准 | `FLPARITY-011`（跨端 hover 基线）  [release: 0.70] [surface: slint] [class: feature] |

**`FLPARITY-048` 目的地行 tooltip 只在标签被截断时出现（b176 实测立项，b197 收口，1 pt / P2 / `Integrated`）**：
① **上游真判据**：pinned `be847366` 的 `test/widgets/sidebar_test.dart` 钉住 rail 每行有 tooltip、展开态短标签无 tooltip、展开态超长西里尔标签保留 tooltip；prism_ui `lib/sidebar.dart` 先算 `labelWidth = rowWidth - iconInset - iconSize - 2*labelGap`，再读 `TextPainter(maxLines: 1).layout(maxWidth: labelWidth)` 的 `didExceedMaxLines`。本仓 Slint 1.18 `Text` 不暴露 elide 读回，b176 因此按自底向上铁律停在上层之外，等底层文字宽度事实。
② **底层先裁决**：新增 `infiltrator_contract::sidebar_label` 的 `SidebarLabelGeometry`（240px 列 / 8px leading / 16px trailing / 24px 图标 / 12px gap / 14px label size / scale），以一处 `available_px()` 给出 180px，并用既有 `text_truncation::plan_truncation` 的 `TextMeasure` 规则回答 `is_truncated()`；非法宽度/NaN 诚实返回「未截断」。`infiltrator_presentation::sidebar_label_projection` 用 `infiltrator_shared::effect_assets::char_width_em` 实现度量桥，缩放同时作用于可用宽度与字号，避免两个真源。
③ **表面纯消费**：`NavigationSlot` 增 `label_truncated: bool`；`lumen_projection.rs` 按当前 `page_scale_percent` 与**实际绘制词**（四个主项走 `PageTitles.page-name` 的 msgid，其余用投影 label）计算它，并在 `project_snapshot` 里按快照语言重新投影导航，杜绝语言切换后标签与截断不同步。`sidebar.slint` 只按 `!labelled || label_truncated` 条件挂载原生 `Tooltip`；rail 每行都有完整词，展开态短标签没有，展开态截断标签保留。
④ **测试与像素**：contract 5 条、presentation 5 条、Slint lib 2 条新增单测覆盖短/超长中文与西里尔标签、缩放、非法盒、空串、主项显示词；三包 nextest **1372/1372**、Slint lib nextest **29/29**、定向 clippy `--lib -D warnings` 与 `cargo fmt --check` 全绿；`slint-syntax-guard` 100% PASS、`slint-dead-input` findings=0、`slint-rail-edge-dialect` 待统一批次复核。诊断批 `20261111T035742Z_d20b90df8159_dirty_1198518` 的 `overview-dark/image.png` 与已发布 `overview-dark.png` **sha256 同为 `b66c11ab17c2…`、全帧差异 0 px**：tooltip 只在 hover 出现，捕获台架按设计不投指针，故零重采、零像素变化、零 manifest 变化。
⑤ **诚实边界**：共享度量是随包字体的半/全/零宽字符近似，不是 shaping/kerning 级 glyph advance；`SidebarLabelGeometry::DESKTOP` 是桌面展开档的度量几何，ultra 280px 列与未来缩放由 `scale_percent` / 新几何实例扩展，不在 UI 层猜列宽；hover tooltip 本身不进像素回执；全仓 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py` 仍待统一批次；另一会话未提交的 Bevy 像素仍是全仓身份门唯一红腿。

**待验证范围**：
- 单元（本机可复跑）：`cargo nextest run -p infiltrator-contract -p infiltrator-presentation -p infiltrator-slint`（1372/1372）、`cargo nextest run -p infiltrator-slint --lib`（29/29）、`cargo clippy -p infiltrator-contract -p infiltrator-presentation -p infiltrator-slint --lib -- -D warnings`、`cargo fmt` 三包 `--check`。
- 守卫（本机可复跑）：`slint-syntax-guard` 100% PASS、`slint-dead-input` 0、`slint-theme-channel-guard` 0/8、`doc-governance`、`closure-questions 8/8`、双表面 `space_utilization --enforce`、`receipt-freshness 0`。
- 像素（本机可复跑）：诊断批 `20261111T035742Z_d20b90df8159_dirty_1198518` 与发布 `overview-dark.png` 逐字节相同；hover tooltip 的交互证据仍需带指针台架，按既有诚实边界不冒充已验收。
- 统一批次：本文件 §0.1 的 b206 结果已更新；全仓测试/Clippy/fmt 通过，但结构门别名与跨表面产品回执仍未收口，本条保持 `Integrated`。

**证据身份**：contract/presentation/Slint 三包 1372/1372、Slint lib 29/29、诊断批 `20261111T035742Z_d20b90df8159_dirty_1198518`（`overview-dark` sha256 `b66c11ab17c2…` == 发布帧）。

## 12.74 Iced 连接与日志成为独立观察页（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SPACEUTIL-014` | `Integrated` / P1（b190 实测立项、b205 收口，待统一批次办结） | 2 | infiltrator-contract（`FeatureSpec::iced_page`）+ infiltrator-iced（`Route::{Connections,Logs}`、观察页、列表滚动 owner、捕获几何）+ 全量 Iced 像素矩阵与路由守卫 | `SPACEUTIL-013`（页身卡 owner）、`SPACEUTIL-012`（契约形态映射）  [release: 0.70] [surface: iced] [class: feature] |

**`SPACEUTIL-014` Iced 的 `Connections` / `Logs` 不再折在 runtime 页里（b190 立项、b205 收口，2 pt / P1 / `Integrated`）**：

① **架构缺口**：共享导航注册表已有 `Connections` / `Logs`，但 Iced 曾把两项都映射到 `Route::Runtime`，多个目的地因此共享选中态，业务捕获矩阵也把独立能力拍在 runtime 页。现由独立 typed route 承载，demo 路由、侧栏单选、运行态订阅与矩阵 `page` carrier 同批对齐；形态仍由共享 `FeatureSpec` 派生，契约阈值和 `page-structure.json` 不变。
② **连接页几何根因**：独立页接线后，紧凑搜索高亮帧仍无法发布——探针测整张连接行，行底部被内部列表滚动窗裁掉；分组列表也没有发布独立页滚动 ID。平铺与分组两种列表现在共用 `CONNECTIONS_PAGE_SCROLL_ID`，搜索高亮捕获量实际可见的文字锚点；窄档 headline 纵排，主机名单行，避免 chip 与操作控件把主机名挤成竖排碎字。
③ **日志页像素根因**：结果视口用森林皮肤近地色 `control_bg` 铺满页身，而实际页面地面采样色与该表面距离不足，被真实像素判定成内部死带；搜索帧实测标准 **62.0%**、紧凑 **26.0%**，超 `framed` 4%。移除这层近地表面并让滚动区透明并入页身卡，没放宽阈值、没记欠账。
④ **定向证据**：Iced nextest 阶段性 **638/638**；路由守卫 `iced-observation-routes-guard.py --self-test` **8/8**、enforce 0；完整矩阵最终为 **188/188**，binary SHA 和 run ID 在 2026-11-11 b205 capture manifest；发布矩阵 `space_utilization --surface iced --enforce` **0 违规**，`receipt-freshness-guard.py` **0 违规**。日志样式修复前诊断 run `20261111T094030Z_8e1c2a6d7c71_dirty_3157883` 的四帧复测已证明根因修复将两条超标收敛到 0；随后完整 188 帧按最终代码重采。
⑤ **待验证范围**：
- 单元：最终代码下重跑 `cargo nextest run -p infiltrator-iced --features capture-tools -j 2` 与 `cargo clippy -p infiltrator-iced --all-targets --features capture-tools -- -D warnings`。
- 守卫：`iced-observation-routes-guard.py` self-test/enforce、`iced-sidebar-nav-guard`、`iced-dead-input-guard`、矩阵 `generate_unified_matrix.py --check --surface=iced --surface=slint`、回执新鲜度。
- 像素：完整 Iced 188 帧发布批、`space_utilization --surface iced --enforce`；刷新 Iced about/settings、sync-restore 既有别名摘要。全仓身份门另有 Bevy 并行工作流像素差异，按文件所有权单独归属。
- 统一批次：本文件 §0.1 的 b206 结果已更新；全仓测试/Clippy/fmt 通过，但结构门别名与跨表面产品回执仍未收口，本条保持 `Integrated`。

**证据身份**：Iced nextest 638/638、路由守卫 self-test 8/8 与 enforce 0 findings、源码指纹回归单测 1/1、最终 188 帧发布 run `20261111T101129Z_8e1c2a6d7c71_dirty_3339388`（binary SHA-256 `59f611a2b60c27b96476e6f46e99ceff61891c48ad3804fe96edd636e5af7ea0`，source fingerprint `25d635ddc8fa5d3941d1ad5deb638f8f1583fc36a656893e212030997eb45a72`）、空间违规 0、回执新鲜度违规 0；搜索日志 near-ground 根因复测 run `20261111T094030Z_8e1c2a6d7c71_dirty_3157883`。

## 12.75 回执的页身原点与桌面标题栏挂载（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SPACEUTIL-015` | `Integrated` / P1（b207 实测立项并交付，待统一批次办结） | 3 | infiltrator-contract（`shell_receipt` 的 `shell_top_air_px` / `shell_bottom_air_px` 语义）+ infiltrator-slint（`desktop_window_chrome.rs`、`ui/lumen-app.slint`、`ui/components/app_chrome.slint`、`src/demo.rs`）+ `scripts/parity/space_utilization.py`（planted fixture 与像素腿）+ `scripts/quality/slint-viewport-tier-guard.py` | `SPACEUTIL-007`（回执建盒）、`SPACEUTIL-006`（chrome 与密度分离）、`FLPARITY-018`（CSD 标题栏）  [release: 0.70] [surface: slint] [class: feature] |

**`SPACEUTIL-015` 回执必须说「窗边到页身」，桌面标题栏不得由页面密度决定（b207 交付，3 pt / P1 / `Integrated`）**：

① **两条真实缺陷都由像素与回执同时证明**：(a) **坐标原点**——已发布帧 `overview-dark`（1180×780）的页身实际从 y=48 起画（40px 自绘标题栏 + 8u 页身空气），而 `CAPTURE_CHROME` 只发布 `shell_top_air_px=8`，判定器 `content_box()` 因此从 y=8 开始量，把 40 行标题栏像素当成页身内容/页尾空地记账；720×480 rail 帧更报 `shell_top_air_px=0`。根因是 Slint 把**页身组件内部的 padding** 当成**窗口坐标**发布。(b) **挂载条件**——`if !root.android-platform && !root.compact-layout: DesktopTitleBar` 让「页面密度」决定「窗口 chrome」，于是 frameless 桌面在 rail / 折叠态**整条标题栏连同最小化/最大化/关闭控件一起消失**（旧发布帧 `overview-compact-dark` 实测顶部无任何窗控，而 FlClash 真实场景图在收起侧栏时窗控仍在）。
② **自底向上收口，不在 UI 猜数**：契约 `shell_receipt::ShellChromeFacts` 把两个字段的语义钉成「窗口边缘到页身测量盒的距离（含祖先偏移：标题栏带 / safe area）+ 页身自己的空气」，不再只描述组件 padding；Slint 顶边发布 `AppBody.y + page-content-padding-top`、底边发布 `window.height - AppBody.y - AppBody.height + page-content-padding-bottom`，即**由画出这些像素的外壳实测**，判定器与任何 Python 常量都不再记标题栏高度（既有「判定器记标题栏高度即违规」腿继续为 0）。
③ **chrome 与密度彻底分离**：新增 `desktop_window_chrome::install()`（宿主唯一写者），一次读 `WindowChrome::FRAMELESS` 同时决定 `set_frameless` 与挂载带 `desktop-title-bar-units`；`.slint` 只消费该带（`if root.desktop-title-bar-units > 0`、页身 `y = safe-top + band`、`height -= band`），**表面不再持有 40px 字面量**；`src/demo.rs` 的第二次 `set_frameless(true)` 同批删除，不留两个窗饰写者。`compact-layout` 从此只回答页面密度。
④ **实测结果**：标准帧 `shell_top_air_px` 8 → **46**、rail 帧 0 → **38**；rail 帧导航栈底 398 → **436**（整条栈随带下移），带标签帧栈底 486 → **484**、折叠钮带 106 → **104**（与 38px 契约带自洽）。`overview-compact-dark` 真实像素复核：顶部出现 `Lumen` + 速率胶囊 + 搜索 + 三枚窗控，页身仍按紧凑密度排布。判定器 planted fixture 的「published shell really draws」注释此前仍写 8/0/106，本批把它改为实测的 46/38/104 与对应栈底，并让 `_icon_rail` 的种植像素随带下移——**修 fixture 而非放宽断言**。收口期实测仅改 fixture 仍不自证：把带高改回 8/0/106，种植像素与种植回执一起漂移，其余 62 项全绿。据此补第 63 项 planted `test_the_planted_origins_follow_the_contract_band`，从契约源码读条带并断言 rail 顶距==带高、带标签顶距>带高、种植导航墨迹不得落在带内；改回旧原点实测恰好该单项 FAIL（`0 != 38`），`--self-test` **63/63**。
⑤ **门禁跟上（对 HEAD 真实旧代码验咬）**：`slint-viewport-tier-guard.py` planted 自测 36 → **41/41**，新增「回执漏掉页身窗口原点（顶/底各一条）」「标题栏挂载不再读规划带」「带高被写成表面字面量」「捕获宿主自行装饰窗口」「宿主不再从契约规划 chrome」五腿；把 HEAD 的旧 `.slint` / `demo.rs` 喂给 enforce 腿实测报 **10 条** findings，改后 0 条。
⑥ **像素身份**：整批 199/199 重采发布 run `20261111T133556Z_14d5cbbf6ef1_dirty_153449`（418s），`space_utilization --surface slint --enforce` **violations=0**（rail 轴 `chrome_band` 0.0% / `void` 6.2%，限 8%），`receipt-freshness 0`；Slint 侧 5 条别名摘要按新字节刷新并逐条实测 摘要==实际字节==canonical，`screenshot-identity` 的 Slint 腿 0 违规（全仓仅剩另一会话的 Bevy `runtime-dark`/`overview-dark` 别名 1 条）。发布后改的仅是纯重构（把 chrome 宿主拆成 `desktop_window_chrome.rs`）与测试/判定器/守卫，两帧复采证明像素逐字节不变，故沿用该满批回执。
⑦ **定向证据（L）**：`cargo nextest run -p infiltrator-contract -p infiltrator-slint --locked` **982/982**（run `7123c0ed-f3dc-4db2-ba50-01b62d48ad08`，含新用例「planned band == 契约 chrome 高度」）；`cargo clippy -p infiltrator-contract -p infiltrator-slint --all-targets -- -D warnings` 与 `cargo check -p infiltrator-slint --features gpu-skia,capture-tools` exit 0；`cargo fmt --all --check` 0 偏差；`slint-viewport-tier-guard` 41/41 + enforce 0、`slint-syntax-guard` 100% PASS、`slint-dead-input` findings=0 / allowed=8、`slint-mobile-chrome` 0、`line-guard` 0（`lib.rs` 937 行曾超 800 预算，按业务缝拆出 chrome 宿主后归零）、`import-guard` 0、`typed-state` 0、`implicit-state` 23/0/0、`doc-governance OK`、`closure-questions 8/8`、`space_utilization --self-test` 63/63。
⑧ **待验证范围**：
- 单元：统一批次复跑 `cargo nextest run --workspace`（含 contract `the_frameless_style_owns_a_real_drag_strip` 新增的 38px 钉值断言）。
- 守卫：`slint-viewport-tier-guard` 自测/enforce、`screenshot-identity`、`receipt-freshness`、`space_utilization --enforce`（两表面）与全仓结构门。
- 像素：Slint 199 帧已发布；Iced 侧回执口径未随本批改写（其 `shell_top_air_px` 由 `chrome_strip` 挂载高度给出，本已含条带），统一批次需复跑 `--surface iced --enforce` 确认无回归。
- 设备：Android 三 flavor 未取本批实机回执——紧凑/触摸外壳不挂桌面标题栏，`desktop-title-bar-units` 恒 0，故 Android 像素不受本批影响，但仍按截图认证硬门要求补证。
- 统一批次：本文件 §0.1 的 b206 结果不适用本批；全仓 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py` 仍待统一批次，Bevy 并行像素差异按文件所有权单独归属。

**证据身份**：contract+Slint nextest **982/982**（run `7123c0ed-f3dc-4db2-ba50-01b62d48ad08`）、`slint-viewport-tier-guard --self-test` **41/41** 且 enforce findings=0、HEAD 旧源码喂入 enforce 腿实测 **10 findings**、发布批 `20261111T133556Z_14d5cbbf6ef1_dirty_153449`（199/199，418s）`--surface slint --enforce` violations=0 / `receipt-freshness` 0、`space_utilization --self-test` 63/63、诊断复采 run `20261111T143739Z_14d5cbbf6ef1_dirty_489754` 两帧与发布帧 sha256 逐字节相同（`f3e687a9…` / `f894f449…`）。

## 12.76 Profiles 页面按上游 300px 规则重排（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `FLPROFILES-001` | `Integrated` / P1（b208 实测立项并交付，待统一批次办结） | 2 | infiltrator-contract（`responsive_viewport::profile_columns`、`page_structure` v12 导出 `profile_grid`）+ `scripts/generate_viewport_ladder.py` + infiltrator-slint（`ui/pages/page_profiles.slint`）+ `scripts/quality/{slint-viewport-tier-guard,sidebar-expansion-owner-guard}.py` | `FLPARITY-003`（仪表盘卡片密度）、`SPACEUTIL-001`（空间利用率标准）  [release: 0.70] [surface: slint] [class: feature] |

**`FLPROFILES-001` Profiles 页面按 FlClash 300px 规则重排（b208 交付，2 pt / P1 / `Integrated`）**：

① **上游源码实测**：pinned FlClash `lib/common/layout.dart` 定义 `profileItemMinWidth = 300.0`、`_profilesMaxColumns = 3`；`getProfilesColumns(viewWidth, spacing)` 用 `(viewWidth + spacing) / (300 + spacing)` 取整并夹到 1..3。本仓 Slint Profiles 页 `for profile: ProfileCardSurface` 是固定单列，1180 页身 940px 只画一列卡（旧帧每卡 ~880px），违背同一宽度下参照物的 1–3 列规则。
② **自底向上收口**：契约 `responsive_viewport` 新增 `PROFILE_MIN_ITEM_WIDTH_PX=300` / `PROFILE_MAX_COLUMNS=3` 与 `profile_columns()`；`page_structure` 导出升 **v12** 并新增 `profile_grid`；生成器 `generate_viewport_ladder.py` 升 v12 并新增 `ViewportLadder.profile_columns(page-width, gap)`；页面 `page_profiles.slint` 改为 `GridLayout`，消费生成 lookup，紧凑档仍单列。
③ **像素与门**：整批 199/199 重采发布 run `20261111T163713Z_75e05722ce81_dirty_999303`（394s），`space_utilization --surface slint --enforce` violations=0、`receipt-freshness 0`；实测 1180 页身 940px 为 2 列（每卡 ~420px，超 300px 底线），紧凑 720 档仍 1 列。contract nextest **594/594**、Slint nextest **389/389**、contract/Slint clippy `--all-targets -D warnings`、`cargo fmt --all --check` 全绿；`slint-viewport-tier-guard` 41/41 + enforce 0、`sidebar-expansion-owner-guard` 9/9 + enforce 0、`slint-dashboard-grid-guard` 0、`slint-syntax-guard` 100% PASS。
④ **待验证范围**：统一批次复跑 `cargo nextest run --workspace` 与全仓结构门；`resolve_surface_evidence.py` 与跨表面 parity 收口仍待产品级回执；另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 像素别名仍是全仓身份门唯一红腿，本条不负责该红腿。
⑤ **证据身份**：contract nextest **594/594**、Slint nextest **389/389**、发布批 `20261111T163713Z_75e05722ce81_dirty_999303`（199/199，394s）、`space_utilization --surface slint --enforce` violations=0、`receipt-freshness` 0、`slint-viewport-tier-guard` 41/41、`sidebar-expansion-owner-guard` 9/9、`slint-dashboard-grid-guard` 0、`slint-syntax-guard` 100% PASS。

## 12.77 Iced 侧栏宽度只读契约（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `ICEDRAIL-001` | `Integrated` / P2（b209 实测立项并交付，待统一批次办结） | 1 | infiltrator-iced（`view/sidebar.rs`、`tests/gui/{responsive_elasticity_tests,view_sidebar_tests}.rs`）+ `scripts/quality/iced-sidebar-nav-guard.py` | `SPACEUTIL-011`（Iced 侧栏与 Slint 同一条律法）  [release: 0.70] [surface: slint] [class: feature] |

**`ICEDRAIL-001` Iced 侧栏宽度只读契约（b209 交付，1 pt / P2 / `Integrated`）**：

① **缺口**：`view/sidebar.rs` 自持 `SIDEBAR_WIDTH=240.0` / `RAIL_WIDTH=64.0`，注释自称 mirror `SidebarForm::width_px()`，同一几何两个真源。
② **收口**：删除字面量；标签列宽度直接 `form.width_px().expect(...)`，rail 宽度 `SidebarForm::Rail.width_px().expect(...)`；测试改钉契约值（64/240/280）。
③ **门禁**：`iced-sidebar-nav-guard.py` 新增第 8 项 planted（宽度字面量回仓即咬），self-test **8/8** + enforce 0；Iced nextest **547/547**、clippy `--all-targets -D warnings`、`cargo fmt --all --check` 全绿；`space_utilization --surface iced --enforce` 188 帧 violations=0、`receipt-freshness 0`（零像素变化，无需重采）。
④ **待验证范围**：统一批次复跑 `cargo nextest run --workspace` 与全仓结构门；另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 像素别名仍是全仓身份门唯一红腿，本条不负责该红腿。
⑤ **证据身份**：Iced nextest **547/547**、guard self-test **8/8** + enforce 0、Iced 188 帧 `--enforce` violations=0、`receipt-freshness` 0。

## 12.78 Iced 流量统计成为独立目的地（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `ICEDTRAFFIC-001` | `Integrated` / P1（b210 立项、b211 收口，待统一批次办结） | 3 | infiltrator-contract（`shell_navigation`、`page_structure`、v13 导出）+ infiltrator-iced（`Route::Traffic`、侧栏、观察页、捕获几何）+ Iced 矩阵与守卫 | `SPACEUTIL-014`（独立页先例）、`TRAFFICAUDIT-001`（审计读回已交付）  [release: 0.70] [surface: iced] [class: feature] |

**`ICEDTRAFFIC-001` Iced 的流量统计成为独立目的地（b211 交付，3 pt / P1 / `Integrated`）**：

① **架构缺口**：共享注册表已有 surface-local `traffic` 行，Iced 却把它折到 `Route::Runtime`，而契约 `destination_for_route` 又把 `Runtime` 自身折成 `traffic`；设置页 Runtime 与流量页因此共用选中态。旧 `runtime-traffic-audit-*` 两帧 `CAPTURE_READY page=runtime` 借 `content` 82% 上限判定，独立流量页从未按自己的形态测量。pinned ClashParty `72af7d8` 的 `/traffic` 是独立路由。
② **自底向上收口**：契约把 `Runtime` 归 Settings、`Traffic` / `RuntimeWorkbench` 归 `SurfaceLocal("traffic")`；`page_structure` 以 typed `PageShapeOwner` 表达「共享页 / surface-local 目的地」，v13 导出 `traffic` slug 为 `framed` 4%，生成器与两个版本守卫共用 `scripts/parity/page_structure_version.py` 一处版本 pin。Iced 新增 `Route::Traffic` 与只读共享契约的 `navigation_target()`，侧栏单选、demo 路由、观察页 body / 滚动 ID、捕获几何与路由守卫同批迁移；`capture-iced-matrix.sh` 的 `runtime-traffic`→`runtime` 别名删除，旧两帧退役，新增页顶与审计卡各一对标准/紧凑帧，矩阵 188 → **190 帧**。
③ **定向证据**：`--locked` contract+shared+Iced nextest **1313/1313**、定向 clippy `--all-targets -D warnings`、`cargo fmt --all --check`；`iced-observation-routes-guard` **13/13**、`iced-sidebar-nav-guard` **8/8**、`sidebar-expansion-owner-guard` **10/10**、`slint-viewport-tier-guard` **41/41**、`flclash-sidebar-void-guard` **7/7**、`space_utilization --self-test` **63/63** + `--check-export` current + Iced **190** / Slint **199** 帧 `--enforce` violations=0；`receipt-freshness` 0、Iced 5 条别名摘要刷新、`generate_unified_matrix --check` 双表面一致、`doc-governance` / `line` / `import` / `typed-state` / `implicit-state` / `closure-questions` 全 0。
④ **待验证范围**：统一批次复跑 `cargo nextest run --workspace`、全仓 Clippy / 结构门全腿与 `resolve_surface_evidence.py`；另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 像素别名仍是全仓身份门唯一红腿，本条不负责该红腿。Bevy 继续把流量并入概览，台架不投指针，选区证据来自同一条生产消息路径。
⑤ **证据身份**：Iced 190/190 帧发布 run `20261111T192135Z_a866e860b2d7_dirty_1788701`（binary SHA-256 `0b9d58144cab3302a8efe139c6845be73c739e4460f3032aa03823ce694eace8`）、Iced nextest 1313/1313（三包合并）、路由守卫 13/13 + enforce 0、空间门 0 违规、回执新鲜度 0。

## 12.79 Slint 代理节点网格按页宽连续裁决（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `FLPROXY-001` | `Integrated` / P1（b212 实测立项并交付，待统一批次办结） | 2 | infiltrator-contract（`responsive_viewport::proxy_node_columns` / `ProxyGridForm` / v14 导出）+ `scripts/generate_viewport_ladder.py` + `crates/infiltrator-slint/ui/pages/page_proxies.slint` + Slint 199 帧回执与守卫 | `FLPROFILES-001`（页宽规则先例）、`SPACEUTIL-005`（导出阶梯单一真源）  [release: 0.70] [surface: slint] [class: feature] |

**`FLPROXY-001` 代理节点网格按页宽连续裁决（b212 交付，2 pt / P1 / `Integrated`）**：

① **真实差距**：pinned FlClash `be847366` 的 `getProxiesColumns` 以 `max(ceil(viewWidth/250),2)` 给列数，由 `tab.dart` 传入 `max(width-32,0)` 的页身可用宽，再由 `tight/standard/loose` 偏好 ±1；真实代理页场景图实测 5 列、每卡 371px ≈ 248dp。本仓 `ViewportTier::proxy_grid_columns` 按窗口档固定 1/2/3/4；1180×780 帧页身 910px 只画 3 列、每卡约 282px，而 `proxies-dark` 空间门 `unused 51.3%` 虽在 `content` 82% 上限内，横向密度仍低于同一宽度规则。
② **自底向上收口**：契约新增 typed `ProxyGridForm::{Stacked, Desktop}`、250/32/两列地板常量与 `proxy_node_columns(form, page-width)`；v14 导出 `proxy_grid` 词表，生成器投影为 `ViewportLadder.proxy_columns(form, page-width)`，旧无消费者 tier 查表同批退役。Slint 页面只按 `LumenTheme.labelled-sidebar` 选 typed 形态并传页身宽；`slint-viewport-tier-guard.py` 新增 3 条 planted（生成函数无人读、私写 250/32、重命名词表），自测 **43/43** + enforce 0。存异：不引入上游三档用户偏好；手机/底栏档保持单列可读，Iced/Bevy 仍消费 tier 查表，跨表面接线按文件所有权后续收口。
③ **像素与门**：诊断批 `20261111T205309Z_58a80f5286b1_dirty_2271974` 四帧复核标准 1180 档 4 列无文字裁切、720/400 档仍单列；整批 **199/199** 重采发布 run `20261111T205728Z_58a80f5286b1_dirty_2295244`（369s），仅 4 张 `proxies-{dark,light,forest,amoled}` 帧与 manifest 变化。`space_utilization --surface slint --enforce` 199 帧 **violations=0**、`receipt-freshness 0`、统一矩阵双表面一致、`screenshot-identity` 唯一红腿仍是另一会话未提交的 Bevy 像素别名。`--check-export` current、生成器 `--check` fresh、契约+Slint nextest **984/984**、定向 Clippy `--all-targets -D warnings`、`cargo fmt --all --check`、Slint 语法门 100%、`doc-governance` / `line` / `import` / `typed-state` / `implicit-state` 全 0。
④ **待验证范围**：统一批次复跑 `cargo nextest run --workspace`、全仓结构门与 `resolve_surface_evidence.py`；另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 像素别名仍是全仓身份门唯一红腿，本条不负责该红腿。Iced / Bevy 的同一页宽规则接线仍待其文件所有权落地后由跨表面切片收口。
⑤ **证据身份**：Slint 199/199 发布 run `20261111T205728Z_58a80f5286b1_dirty_2295244`、诊断 run `20261111T205309Z_58a80f5286b1_dirty_2271974`、契约+Slint nextest **984/984**、`slint-viewport-tier-guard` **43/43** + enforce 0、空间门 0 违规、回执新鲜度 0。

## 12.80 Iced 双网格消费共享页身宽（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `ICEDGRID-001` | `Integrated` / P1（b213 实测立项并交付，待统一批次办结） | 2 | infiltrator-contract（`page_body_width_px` / `ProfileGridForm` / v15 导出）+ infiltrator-iced（profiles / proxies 视图、CaptureSection、diagnostic capture 隔离）+ Slint 生成物与双表面回执 | `FLPROFILES-001` / `FLPROXY-001`（两条页宽规则先例）、`SPACEUTIL-005`（导出阶梯单一真源）  [release: 0.70] [surface: slint] [class: feature] |

**`ICEDGRID-001` Iced 双网格消费共享页身宽（b213 交付，2 pt / P1 / `Integrated`）**：

① **架构缺口**：b208 / b212 的 Profiles 与代理节点规则都要求「页身可用宽」，本仓却只有窗口宽、导航列宽、页边距三个分散事实；Iced 仍把配置卡叠成单列、代理节点按窗口档固定 3 列。另实测诊断批 `INFILTRATOR_CAPTURE_SCENARIOS` 会逐帧覆盖正式 PNG 并把 190 行 manifest 截成 4 行。
② **自底向上收口**：契约新增 `ViewportTier::page_body_width_px(window_width)`，一处扣除导航列与双侧页边距；v15 导出 `profile_grid.forms` / `proxy_grid.forms`，新增 typed `ProfileGridForm::{Stacked, Desktop}`，生成器投影到 Slint，Iced 与 Slint 都按 `labelled_sidebar` 选形态。720×480 诊断证明 profiles 数值上能放 2 列却会把文本挤成竖排碎字，故轨/底栏档固定单列。Iced 新增 `CaptureSection::ProfilesGrid` 与 `profiles-grid-{standard,compact}` 两帧，把配置列表滚入真实视口；标准帧 2 列且卡高按内容收缩。捕获脚本引入 `PUBLISH_CORPUS=0`：过滤批与矩阵覆盖批只写 `.evidence`，完整 canonical 矩阵才发布图像与索引；`iced-observation-routes-guard` 加 planted 自测钉住这条隔离。
③ **证据（L）**：契约+Slint+Iced nextest **1626/1626**、三包 Clippy `--all-targets -D warnings`、fmt；Iced **192/192**、Slint **199/199** 整批重采，`space_utilization --surface iced|slint --enforce` 均 0 违规、`receipt-freshness 0`、`--check-export` current、生成器 `--check` fresh、统一矩阵双表面一致；`slint-viewport-tier-guard` **45/45**、`iced-observation-routes-guard` **14/14**、`sidebar-expansion-owner-guard` **10/10**，doc/line/import/typed-state/implicit-state 全 0。
④ **待验证范围**：统一批次复跑 `cargo nextest run --workspace`、全仓结构门与 `resolve_surface_evidence.py`；另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 像素别名仍是全仓身份门唯一红腿。b225 后注：Bevy 代理网格已改读 `ProxyGridGeometry` / `proxy_node_columns`，Profiles 源码半已由 b223 接线；剩余为 `FLPROFILES-002` 的双视口像素验收。
⑤ **证据身份**：Iced 192/192 发布 run `20261111T220532Z_923ba4af7b2f_dirty_2656390`、Slint 199/199 发布 run `20261111T221050Z_923ba4af7b2f_dirty_2705566`、三包 nextest **1626/1626**、两个网格诊断批 `20261111T220101Z_923ba4af7b2f_dirty_2639332` / `20261111T220246Z_923ba4af7b2f_dirty_2649539`。

## 12.81 已关闭连接的 Core 单一 owner 与权威读回（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `CPPARITY-CLOSED-CORE` | `Integrated` / P1（b214 实测立项并交付，待统一批次办结） | 3 | infiltrator-domain（typed 观察流）+ infiltrator-application（单例 owner、命令读回、Core 装配）+ infiltrator-composition（SurfaceReader 唯一观察入口与 snapshot 发布）+ 桌面/Android/iOS 命令组合 | `TRAFFICAUDIT-001`（typed 读回先例）  [release: 0.70] [surface: android] [class: feature] |

**`CPPARITY-CLOSED-CORE` 已关闭连接不再是空 owner（b214 交付，3 pt / P1 / `Integrated`）**：

① **架构缺口**：契约已有 `ClosedConnectionsSnapshot`，但 `surface_reader.rs` 固定发布空值，clear dispatch 固定返回 `Ok(())`；若把历史挂在每次构造的 `ConnectionApplication` 上，admin、monitoring 与 surface reader 会各持一份影子历史。
② **自底向上收口**：domain 新增 `ClosedConnectionHistory`，以 `NoBaseline / Tracking { scope, revision }` typed 两态表达观察流，首帧只建基线、同一 scope 的后续成员差集留存最后事实、旧 revision 拒绝回滚、换 scope 重置、容量淘汰保留 lifetime total；`ClosedConnectionsApplication` 与 `TrafficWaveformApplication` 同构，由 `CoreApplication` 单例持有，桌面 / Android / iOS 只拿 clone；SurfaceReader 是唯一观察入口，成功观测后喂 owner 并发布同一份 `closed_connections` 读回；`ClearClosedConnections` 走 `LocalOnly` 并校验清空后的权威读回。
③ **定向证据（L）**：`cargo nextest run --locked -p infiltrator-domain -p infiltrator-application -p infiltrator-composition` **1385/1385**；六包 `cargo clippy --all-targets -- -D warnings`、`cargo fmt --all --check`；`line` / `import` / `typed-state` / `implicit-state` / `closure-questions` 全 0；组合回归以 fake port 给出两个 scoped 观测，证明第一次读为空、第二次读发布 `total_closed=1` 与 `c-1`，clear 后下一帧为空。
④ **待验证范围**：统一批次复跑 `cargo nextest run --locked --workspace`、全仓结构门与 `resolve_surface_evidence.py`；`CPPARITY-CLOSED-UI`（typed 页签、演示数据、双视口真实像素回执和截图认证）仍在现在佛，本条不声称 UI 已接入；另一会话的 Bevy 文件按所有权纪律未触碰。
⑤ **证据身份**：三包 nextest **1385/1385**、六包 Clippy 0 warning、`line budget 2968 files / 0`、import `2968 / 0`、`typed-state 0`、`implicit-state 23/0/0`、`closure-questions 8/8`。

## 12.82 页面密度不再跟随侧栏折叠偏好，取证回执不再索引半写文件（2条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SPACEUTIL-016` | `Integrated` / P1（b216 实测立项并交付，待统一批次办结） | 2 | scripts/generate_viewport_ladder.py（新增 `labelled_sidebar(tier)` 投影）+ infiltrator-slint（`ui/components/theme.slint` 的 `desktop-page`、`ui/lumen-app.slint` 的 `compact-layout`、`ui/pages/page_proxies.slint` / `page_profiles.slint` 的网格形态）+ `scripts/quality/slint-viewport-tier-guard.py`（`page_density_findings()`）+ Slint 199 帧整批重采 | `SPACEUTIL-006`（反方向的同一混淆）、`FLPARITY-050`（标题栏条带）  [release: 0.70] [surface: slint] [class: feature] |
| `SPACEUTIL-017` | `Integrated` / P2（b216 实测立项并交付，待统一批次办结） | 1 | `scripts/parity/capture_attempt.sh`（`capture_settled_image()`）+ `scripts/capture-{slint,iced,bevy}-matrix.sh` 三处调用点 + `scripts/parity/test_capture_attempt.py` | `SPACEUTIL-007`（回执即判据来源）  [release: 0.70] [surface: slint] [class: feature] |

**`SPACEUTIL-016` 折叠侧栏不再把桌面页做成手机页（b216 交付，2 pt / P1 / `Integrated`）**：

① **真正找到的问题（上游源码 + 本仓已发布像素同时证明）**：pinned FlClash 的 `sidebarExpanded` 只出现在一处算术——`prism_ui/lib/sidebar.dart` 的 `expanded ? _expandedWidth(220) : _compactWidth(48)`；页面形态来自另一个事实 `lib/common/layout.dart::getViewMode(width)`，只看窗口宽度。本仓 `lumen-app.slint` 却写 `compact-layout = android-platform || !labelled-sidebar`，而 `labelled-sidebar` 读的是 b172 的 `preference × tier × touch` 变体表，跟着用户折叠偏好走。已发布帧 `sidebar-collapsed-standard`（1180×780）回执实测 `page_margin_px=16 shell_top_air_px=38 shell_bottom_air_px=0`——桌面窗口在收起侧栏后拿到的是手机页几何；同一窗口在 Iced 上是 `margin=40 top=78 bottom=40` 的桌面页。`SPACEUTIL-006` 当年修掉的是反方向（密度布尔决定挂哪种导航），这一半一直没被覆盖。
② **自底向上收口，不新增任何数字**：契约 `tiers[].labelled_sidebar` 本来就是「这一档有没有带标签列」的档事实，与偏好无关；生成器把它投影为 `ViewportLadder.labelled_sidebar(tier)`，`theme.slint` 新增 `desktop-page` 只读该查表，`compact-layout` 与两个网格的 `ProxyGridForm` / `ProfileGridForm` 同批改读 `desktop-page`；侧栏继续读偏好感知的 `sidebar_labelled(...)` 决定画不画标签。旧读法不留兼容轨道。
③ **守卫钉死方向**：`slint-viewport-tier-guard.py` 新增 `page_density_findings()`（生成查表必须存在、`desktop-page` 必须只读 `labelled_sidebar(tier)`、`compact-layout` 与两个网格不得出现 `labelled-sidebar`、侧栏必须保留偏好感知事实），planted 自测 **45 → 48**；三条负例（密度换回偏好读法、网格换回偏好读法、删掉生成查表）实测都会咬。
④ **像素与门（L）**：整批 **199/199** 重采发布 run `20261112T033526Z_d03a849e2929_dirty_433821`（643s）。唯一身份变化就是 `sidebar-collapsed-standard`：回执 `margin 16→30`、`top 38→46`、`bottom 0→72`，`unused` 3.2% → **4.1%**（`dense` 12% 上限内），像素复核为该帧由手机单列流改为桌面四份额网格。`sidebar-collapsed-compact` 逐字节不变（medium 档两种偏好本就是同一 64px 轨），既有别名声明继续成立。`space_utilization --surface slint --enforce` 199 帧 violations=0、`--surface iced` 192 帧 violations=0、侧栏 `chrome_band` 0.0% / `void` 最差 6.2%、欠账台账 `frames` 保持为空；Slint nextest **389/389**、`receipt-freshness 0`、生成器 `--check` fresh、`--check-export` current、`slint-syntax` 100%、`sidebar-expansion-owner` / `flclash-sidebar-expansion` / `doc-governance` / `line` 全 0。

**`SPACEUTIL-017` 截图回执必须索引落定的字节（b216 交付，1 pt / P2 / `Integrated`）**：

① **真正找到的缺陷**：三个矩阵脚本都以「第一次数到 >5000 字节」当作 niri 写完的信号，随后立刻 `sha256sum`。`screenshot-window --write-to-disk true` 会在 PNG 仍在刷新时返回，于是索引可以描述已经不存在的字节。实测发布批 `20261112T031212Z…` 的 `sidebar-collapsed-compact`：manifest 记 `65536 B`（恰为一个 pipe buffer）与对应摘要，而落盘文件是 `75920 B`，`receipt-freshness-guard.py` 报 1 条违规——这是 b216 第一次重采时被真实抓到的。
② **修在一处而非三处**：`scripts/parity/capture_attempt.sh` 新增 `capture_settled_image()`，要求尺寸连续两次轮询不再变化后才一次性读出字节数与摘要并成对返回；三个矩阵脚本同批改用它，删除各自的 `stat`/`sha256sum` 内联读法，不留第二套等待策略。
③ **门禁自证（L）**：`scripts/parity/test_capture_attempt.py` 由 2 项扩到 **6 项**：settled 摘要==最终字节、持续增长中的文件必须等到落定（断言读到的字节与摘要都等于写完后那份）、缺失/过小文件拒收、三个脚本都不得再各自取摘要。修复后整批重采 **199/199**，逐行复核 manifest 的 `bytes`/`sha256` 与实际 PNG **0 处不符**，`receipt-freshness violations=0`。
④ **诚实边界**：本条改的是证据管线，不改任何阈值、判据或页面绘制；`proxies-search-highlight-compact` 与 `dns-hosts-editor-standard` 两帧在三次运行间字节抖动，属既有的动画相位/提示条时序非确定性（b173 已记 `proxies-search-highlight` 为唯一差异帧），本批不为其放宽任何门，也不声称已收口该非确定性。

## 12.83 页身左右留白只有一个契约值，且只付一次（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SPACEUTIL-018` | `Integrated` / P1（b217 上游源码 + 像素实测立项，b218 交付，待统一批次办结） | 3 | infiltrator-contract（`PAGE_PADDING_PX` / v16 导出 / 退役 `content_padding_px` ramp 与 `PROXY_GRID_INSET_PX` 双重扣减）+ infiltrator-slint（`theme.slint` / `app_body.slint` 只读生成值）+ infiltrator-iced（`view_root` / `sidebar_chrome` / `rules_list` / 四处测试）+ `scripts/generate_viewport_ladder.py` + `scripts/parity/space_utilization.py` + `scripts/quality/slint-viewport-tier-guard.py` + 两表面整批重采与别名摘要 | `FLPROXY-001` / `ICEDGRID-001`（页宽规则先例）、`SPACEUTIL-007`（回执自述几何）  [release: 0.70] [surface: slint] [class: feature] |

**`SPACEUTIL-018` 页身左右留白只付一次 16dp（b218 交付，3 pt / P1 / `Integrated`）**：

① **真正找到的问题**：pinned FlClash 五条源码把左右留白钉成同一个 16dp 且只付一次（依据与逐像素折算见参照基准 §20、L2 标准 §13）；本仓四份副本：Slint 桌面 30u / 紧凑 16u、Iced 16/24/40/48 按档 ramp、Bevy 12px，且 `proxy_node_columns()` 在 `page_body_width_px()` 已扣留白之后再扣 32，把上游那个「32 = 左右各 16」当成第二个 inset。
② **收口**：契约发布 `PAGE_PADDING_PX = 16`（故意不是 `TierFact` 字段）、删除 `content_padding_px()` 与 `PROXY_GRID_INSET_PX` 及导出键 `page_inset_px`，`page-structure.json` 升 **v16** 并新增 `page_padding.px`；生成器导出唯一 `ViewportLadder.page-padding` 且 `proxy_columns` 不再二次扣减；Slint 两个页边距 token 合一并由 `page-margin` 单一读取，Iced 四处消费点与 `shell_chrome_facts()` 的多余 `ViewportTier` 参数同批清退，无兼容轨道。
③ **门禁**：判定器 `page_padding_px()` 逐帧只读导出、`chrome_findings()` 拒绝私自画 30/40/12px 的帧，`--self-test` **63 → 64**；梯守卫新增 `page_gutter_findings()` 四条规则与五条 planted，`--self-test` **48 → 53**，enforce 0。
④ **像素与门（L）**：Slint **199/199** 发布 run `20261112T052158Z_79bf9f28e20f_dirty_1094075`、Iced **192/192** 发布 run `20261112T052858Z_79bf9f28e20f_dirty_1173512`；两表面 `--enforce` violations=0、欠账台账 `frames` 保持为空、`receipt-freshness 0`、10 条别名摘要按新字节刷新（唯一红腿仍是另一会话未提交的 Bevy `runtime-dark` / `overview-dark` 别名）。实测页身宽逐档**完全一致**：expanded `908`、medium `624`、compact `368`、折叠桌面 `1084`（此前 Slint 880 / Iced 860）；expanded 124 帧 `unused` 中位 **3.9%** 与上一批逐字相同，网格列数在采集窗口逐个不变，属留白归位而非排布改道。
⑤ **定向证据（L）**：contract+Slint+Iced nextest **1535/1535**、三包 Clippy `--all-targets -D warnings`、`cargo fmt --all --check`；`--check-export` current、生成器 `--check` fresh、`--self-test` 64/64、梯守卫 53/53 + enforce 0、双表面矩阵一致、doc/line/import/typed-state/implicit-state/syntax/dead-input/flag/closure 全 0。
⑥ **待验证范围**：统一批次复跑 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py`；Bevy 的 12px 副本仍由另一会话持有，随 `FLPROFILES-002` 接线时消费同一导出值（本条不声称 Bevy 已接入）。

## 12.84 旗面只有一个清单：Iced 不再画 emoji 字形（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `FLAGART-001` | `Integrated` / P2（b193 实测立项，b219 交付，待统一批次办结） | 2 | infiltrator-contract（`geo_region::NodeRegion` 单一地区真源）+ infiltrator-shared（`country_flags` 只出 ISO 代码）+ infiltrator-presentation（`outbound_flag_code` / `flag_code` / 聚合行去掉 emoji 槽）+ infiltrator-iced（`flag_plate` 组件 + `generate_flag_assets.py` 生成的 258 面字节表）+ infiltrator-bevy-ui（`NodeFlagText` / restamp / 聚合行改文字代码）+ `scripts/quality/flag-plate-guard.py` + Iced 192 帧整批重采 | `SLINT-020`（国旗只有一个几何）、`DSGSTD-001`（资源权威）  [release: 0.70] [surface: slint] [class: feature] |

**`FLAGART-001` 旗面不再取决于系统 emoji 字体（b219 交付，2 pt / P2 / `Integrated`）**：

① **真正找到的问题（本仓已发布像素自证）**：用户第五次附同一张裁图后逐帧复核 `crates/infiltrator-iced/docs/screenshots/proxies-dark.png`，HK 节点画的是 **Noto 波浪边 emoji 旗**（红墨迹盒 18×13、顶行跨度 15/18、四角全空，既非 4:3 也非直角），未识别节点 DMIT 画的是 **字面圆形 🌐**（蓝墨迹盒 18×17、长宽比 1.06、四角全空而中心实、填充率 0.703，圆≈0.785 方≈1.0）；`profiles-aggregator-preview-standard.png` 的聚合行同样以 `🇭🇰` 起头。根因不是容器圆角，而是旗面本身是文本字形：`node_flag_emoji` 把 `Region::emoji()` 交给 `role_body_text`，形状、颜色与可用性全押在宿主 emoji 字体上。
② **求同存异的来源**：pinned FlClash 行内是 emoji 或两字母文字徽记，本仓不照抄其 emoji（那正是被驳回的形状），而是让 Iced 消费 Slint 已在用的同一份 `asset-catalog.json` 4:3 直角矢量：`scripts/generate_flag_assets.py` 从 catalog 生成 `crates/infiltrator-iced/src/flag_assets_generated.rs`（258 面，`--check` 新鲜度腿入结构门），`view/flag_plate.rs` 用 `svg::Handle::from_memory` 画同一几何、圆角恒 0，无旗时是方形代码板。
③ **自底向上一次收口（不留双轨）**：地区真源合并为契约 `geo_region`，退役 shared `Region` 私有别名表、`node_flag_emoji`、`GeoRegion::emoji_flag`、`GeoRegion::flag_icon_token`、`proxy_flag_icon_token`、domain `region_flag()` 与 `RegionalClusterSnapshot.flag`（全仓旧符号搜索为 0）；presentation DTO 改 `outbound_flag_code` / `flag_code`，聚合行模板去掉 `{flag}` 槽（代码已由 `{iso}` 给出，删字段而非再造第二份事实）；契约词表补齐 shared 表独有的 9 国与 `HKG`/`hong-kong`/台中/高雄/福冈/圣保罗别名，并新增 typed `NodeRegion`（地理旗 vs DIRECT/REJECT/GLOBAL 三个路由目标，恒无旗）。
④ **门禁**：新守卫 `scripts/quality/flag-plate-guard.py`（FLAGART-001）钉住 catalog↔生成表逐条相等、生成物 fresh、身份层源码不得出现 regional-indicator 序列或 🌐 兜底、退役符号不得回归、`flag_plate` 必须画矢量且零圆角、结构门两腿在场；`--self-test` **8/8**（含删旗、换 glyph、globe 兜底、退役入口、圆角板、漏腿六类 planted 负例），`--mode enforce` findings=0。L2 标准 §3.1 与 §5 判定项第 12 条同批改写，不再声称「四表面都无圆形旗」。
⑤ **像素与门（L）**：Iced **192/192** 整批重采发布 run `20261112T092915Z_4429d9259479_dirty_2279303`（524s，binary sha256 `ac096112…`），**19 帧**身份变化（`proxies-*` 17 帧 + `profiles-aggregator-preview-{standard,compact}`）；发布帧复量 HK 板 **24×18**（4:3）、顶行跨度 **24/24**、四角全实心，DMIT 旗位蓝色像素 **0**、改画方形「—」代码板；`space_utilization --surface iced --enforce` violations=0、`--self-test` 64/64、`receipt-freshness 0`、别名表内无 Iced 帧受影响。Slint 侧 7 帧诊断复采与发布帧 **逐字节相同**（其 fixture 只用两字母代码，词表合并未改变任何已发布旗面），故不重采、不声称变化。
⑥ **待验证范围**：统一批次复跑 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py`；**Bevy 只做到「旗位为 ASCII 代码文字」，其 192 帧像素仍由另一会话持有且已与本批源码不一致**（`overview_restamp.rs` / `node_card.rs` / `proxies_refresh.rs` 属 Bevy `src/`，本批按文件所有权纪律未重采 Bevy 矩阵），矩形栅格板与 Bevy 整批重采留 `FLPROFILES-002` 同批收口；Android 不画旗面 artwork，无需本条像素。

## 12.85 结构门真正跑完每一条腿（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `GATERUN-001` | `Integrated` / P1（b219 实测立项，b220 交付，待统一批次办结） | 2 | `scripts/quality/check-structure.sh`（收集式执行器）+ `scripts/quality/structure-gate-guard.py` + `scripts/quality/structure_gate_ledger.json` + `scripts/test.sh` / `.github/workflows/main-gate.yml` 两条调用腿 | `SPACEUTIL-017`（取证台架自身要可信）、`I18NNAV-001`（本条正是被它漏掉的产品缺陷）  [release: 0.70] [surface: infra] [class: bug] [fix-by: 0.71] [arch: yes] [arch-by: 0.73] |

**`GATERUN-001` 结构门不再在第一道红腿处吞掉后续所有判据（b220 交付，2 pt / P1 / `Integrated`）**：

① **真正找到的问题**：b219 实测证明 `check-structure.sh` 第 2 行 `set -euo pipefail` 让整门在第 64 行
`screenshot-identity-guard --mode enforce`（另一会话未提交的 Bevy 别名，返回 1）当场退出，**第 65 行起
的全部 170+ 条腿在 CI 与本机都从未执行**——包括 `receipt-freshness`、第 113 行 `i18n-guard --mode enforce`、
`design-resource-authority`、b219 新加的 `flag-plate-guard` 两腿。b219 的整门日志里连一行 `flag plate guard`
都没有，所有结果只能靠手工 `sed -n '65,$p'` 切片复跑取得。后果已被证实：`I18NNAV-001` 自 b197 起存在
（`en-US` 侧栏画中文），正因为 i18n 腿排在 abort 之后，121 个批次里没有任何一次门执行过它。
② **收口在执行器而非放宽门**：删除 `set -e`（保留 `-uo pipefail`），193 条腿逐条改为 `gate <cmd...>`；
`gate()` 流式保留原输出、把每条腿的 rc 与首个失败签名写进临时 TSV，红腿仍计入 `FAILED_LEGS`；全批跑完后
一次性打印 `N leg(s) executed, M failed`、列出失败清单，并由 `structure-gate-guard.py --failures` 把实际
红腿集合与 `structure_gate_ledger.json` 对账，最后仍以非零码退出——**红标准绝不降级为绿**。
③ **判据使「已知红腿」不能再当永久借口**：`structure-gate-guard.py`（self-test **11/11**）静态禁止
`set -e`、禁止任何腿绕过收集器（唯一允许未包装的是对账器自身）、要求汇总必须报告执行条数并显式打印失败
清单；运行时要求每条红腿都在台账里写明 owner 与成句理由、声明的命令必须是真实存在的腿、转绿的腿必须
删掉声明（否则会掩盖下一次回归）、新增红腿若不声明立即失败。八类 planted 负例覆盖 `set -e`、裸腿、
缺台账、未声明红腿、陈旧声明、短理由、虚构腿、TSV 解析。
④ **证据（L）**：改前整门在第 39 条腿中止（日志无任何对账器输出）；改后整门实测 **194 条腿全部执行**
（`structure gate: 194 leg(s) executed, 2 failed`），两条红腿逐条带签名列出——`c39 screenshot-identity`
（另一会话的 Bevy 像素别名）与 `c86 i18n-guard --mode enforce`（`literal_errors=4`）——对账器
`194 collector leg(s), reconciled with this run, findings=0`，总 rc 仍为 1；把 `set -e` 改回或在任意腿
去掉 `gate` 前缀，planted 复跑都立即被守卫咬住。`structure-gate-guard --self-test` 11/11、静态 enforce 0。
⑤ **诚实边界**：本批只修执行器与判据，不改两条红腿本身（不同业务结果）；台账保留两条声明，
owner 分别是另一会话的 Bevy 像素与 `I18NNAV-001`，任一转绿须同批删声明。全仓 `--workspace` nextest/clippy
与 `resolve_surface_evidence.py` 仍留统一验证批次；对账器腿自身也计入 194 条执行腿之内。

## 12.86 英文侧栏回到共享文案真源（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `I18NNAV-001` | `Integrated` / P1（b219 实测立项，b221 交付，待统一批次办结） | 2 | `infiltrator-shared` 双产品 PO（四条 top-title）+ `infiltrator-slint`（`lumen_projection.rs` / `sidebar.slint` / demo locale 与 `CAPTURE_NAV` 回执）+ `scripts/capture_slint_scenarios.tsv` / `capture-slint-matrix.sh`（203 帧矩阵与 locale 列）+ `i18n-guard.py` / `receipt-freshness-guard.py` / `sidebar-expansion-owner-guard.py` / `slint-dock-material-guard.py` / `slint-viewport-tier-guard.py` + `structure_gate_ledger.json` | `GATERUN-001`（不可达门被收口后此腿才显红）、`FLPARITY-048`（标签截断事实）、`I18NCAT-001`（更大的目录欠账已据实留在现在佛）  [release: 0.70] [surface: slint] [class: feature] |

**`I18NNAV-001` 桌面导航不再在英文 locale 下画中文（b221 交付，2 pt / P1 / `Integrated`）**：

① **真正找到的问题**：`navigation_display_label` 自 b197 起用 `match item.target` 产出
`"核心概览"/"代理策略"/"配置订阅"/"系统设置"` 四个中文字面量再喂 `lang.tr`；`Lang("en-US").tr(...)`
在七张 locale 表与产品 PO 目录都找不到该 msgid，只能回退中文。同时 `DesktopSideBar` 的
`primary-name` 又让 `PageTitles.page-name` 以第二套词汇覆盖四个主项，而这两个事实都没有被任何
双 locale 像素回执量过：既有 199 帧矩阵固定 `INFILTRATOR_LANG=zh-CN`，`en-US` 根本没有取证入口。
② **收口（一个事实一个真源）**：`project_navigation` 只发布 `ShellPage::sidebar_key()` /
`nav_traffic` 解析出的 localize label；rail 的文字、tooltip 和截断读回都消费 `item.label`，
`primary-name` / `PageTitles` 的第二套 rail 词汇整条退役。四个 `top-title` msgid 补进双 PO
目录（`Overview/Proxies/Profiles/Settings` 与中文原文），桌面 app bar、手机顶栏与 dock 由
同一份编译器驱动目录回答，不再靠中文回退。
③ **判据**：`slint-viewport-tier-guard` 要求 rail 画 `item.label` 且禁止 `primary-name` /
`PageTitles.page-name`，planted 自测 **53 → 55**；`i18n-guard` 新增 top-title PO 目录判据，
同时接入 self-test 与正式 enforce（此前草稿只在自检里重复调用、enforce 根本没接线），
补 planted 负例后 Python 回归 **9 → 13**；`literal_errors=4` → `0`、`slint_catalog_errors=0`。
④ **双 locale 真实像素链**：矩阵从 9 列扩到 10 列并新增 `locale` 事实，四张帧
`sidebar-locale-{zh,en}-{standard,compact}` 覆盖两种语言 × 两种视口；`DemoSettings` 把
`INFILTRATOR_CAPTURE_LANG` 解析为 typed `LanguagePreference`，同时写进启动语言、
`language_settings.preference` 与 settings 页字段，不留下三个互相猜的语言来源。每帧的
`CAPTURE_NAV` 从真实 `NavigationSlot` 模型读回八个标签（hex UTF-8），manifest 发布 locale 列；
`receipt-freshness-guard` 逐帧核对四主项英文 `Overview/Proxies/Profiles/Settings` 与中文词，
并新增错词 planted 负例。199 → **203** 帧整批发发布，`sidebar-expansion-owner-guard` /
`slint-dock-material-guard` / 生成器与统一矩阵测试同步为 203/10 列。
⑤ **另抓到一条更大缺口并据实立项**：全量扫描 60 份 `.slint` 得 411 个唯一 `@tr` msgid，
双 PO 同时缺 **98** 条（96 条 CJK）；本批只把四条 top-title 与桌面导航收口，欠账写进
`slint_tr_catalog_debt.json` 只减台账，由 `I18NCAT-001`（3 pt / P1）在 shared 目录层裁决，
`i18n-guard` 同时禁止新增漏词与陈旧欠账，不把系统性问题伪装成已解决。
⑥ **像素与证据（L）**：发布批 `20261112T122258Z_fc1b3c9033d9_dirty_3042836`（**203/203**，580s，binary sha256 `2dbaafe0…`）；四帧 `CAPTURE_NAV` 实测英文四项 `Overview/Proxies/Profiles/Settings` 与中文四项，`receipt-freshness 0`、`space_utilization --surface slint --enforce` 203 帧 violations=0、`screenshot-identity` 仅另一会话 Bevy 别名红（四条 Slint mixin 摘要已刷新）；`cargo check -p infiltrator-slint --features gpu-skia,capture-tools --bin infiltrator-slint`、
`cargo fmt --all -- --check`、`bash -n scripts/capture-slint-matrix.sh`、定向 `cargo nextest run --locked -p infiltrator-contract -p infiltrator-shared -p infiltrator-slint --features infiltrator-slint/capture-tools --no-fail-fast` **1068/1068**、整门 **194 腿 / 1 红 / findings=0** 通过；`i18n-guard --self-test` /
`--mode enforce` 0、`slint-viewport-tier-guard --self-test` **55/55**、`sidebar-expansion-owner-guard`
12/12、`receipt-freshness-guard` 6/6、`structure-gate-guard` 11/11、生成器 `--check` current；
`structure_gate_ledger.json` 删除已转绿的 i18n 红腿声明，只保留另一会话的 Bevy `screenshot-identity`
红腿。整门实测 **194 腿 / 1 红 / findings=0**，见 [TODO.md](../TODO.md) b221 与八问。
⑦ **待验证范围**：统一批次复跑 `--workspace` nextest/clippy、结构门全腿与 `resolve_surface_evidence.py`；
`I18NCAT-001` 办结前不声称 Slint 全量 `@tr` 已本地化；Bevy 的 192 帧像素仍由另一会话持有，
本批不重采、不碰。

## 12.90 Bevy 代理节点网格回到共享页宽 owner（本批证据切片，不新增待验证条目）

| 项目 | 证据 |
| --- | --- |
| 根因 | Bevy 把 FlClash 页身宽规则写成 `Breakpoint 1/2/3/4` 表，并把 typed `OutboundLayout` 压扁成 `compact_view: bool`；full-mount 与 virtual recycler 各推一次列数 |
| 上游真源 | pinned FlClash `be847366` 的 `lib/common/layout.dart::getProxiesColumns`、`lib/views/proxies/tab.dart::max(width-32,0)` 与 `docs/reference/flclash-desktop/flclash-desktop-proxies.png` |
| owner 链 | `infiltrator-contract::responsive_viewport::proxy_node_columns` → `pages::proxy_grid_geometry::ProxyGridContainer` → `proxies_page` / `group_card_scene` / `proxy_node_scene` / reconcile / `sync_proxies_node_columns` / `sync_proxies_virtual_window` → `bevy-proxy-grid-owner-guard.py` |
| 本地证据 | `cargo fmt --all -- --check`、Bevy `cargo check --all-targets` zero warning、lib nextest **199/199**、定向 headless **27/27**、owner guard **9/9 + 0**、BSN/rem/scene/typed-state/implicit-state 全 0、closure 8/8 |
| 诚实边界 | 源码-only，无 Bevy 192 帧重采；`FLPROFILES-002` 的 standard/compact 双视口像素、全仓结构门与 `resolve_surface_evidence.py` 仍待统一批次；不触碰外部脏文件 |

## 12.91 PublicIpProbe typed owner 与权威读回（本批证据切片，不新增待验证条目）

| 项目 | 证据 |
| --- | --- |
| 根因 | `RefreshPublicIpProbe` 落入 generic unsupported，`SurfaceReader` 发布 `default()`，没有 `Probing` 生产写入者，时间来自硬编码 |
| owner 链 | contract typed state / route stamp → ports probe contract → application refresh + stale answer fence → `CoreApplication` 单例持有 → `SurfaceReader` 真实读回 |
| 本地证据 | 三包 lib nextest **1346/1346**、五包 Clippy `-D warnings`、owner guard **6/6 + enforce 0**、import/line/typed-state/implicit-state 全 0 |
| 诚实边界 | 零 UI/像素/wire/snapshot identity 变化；UI 刷新控件接入、product build receipts 与全仓动态结构门仍留统一批次 |

## 12.89 ClashParty 连接视图 typed 底层 owner（本批证据切片，不新增待验证条目）

## 12.90 旗面清单的 258 个码成为契约地区（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `FLAGCODE-001` | `Integrated` / P2（b219 实测立项，b227 交付，待统一批次办结） | 3 | `asset-catalog.json` → `scripts/generate_flag_assets.py` → contract `flag_codes_generated.rs` / `geo_region.rs` → shared / domain / presentation / Iced / Slint 消费链 + `flag-plate-guard.py` | `FLAGART-001`（过去佛 §12.84）  [release: 0.70] [surface: slint] [class: feature] |

**`FLAGCODE-001` 222 面不可达旗收口（b227 交付，3 pt / P2 / `Integrated`）**：

① **真正找到的问题**：catalog 有 258 面 4:3 直角旗，契约 `GeoRegion` 只有 37 个命名变体，探针实测 222 面
旗从 `"XX-01"` 节点名永远解析不到，emoji 换成矢量清单后这些节点退化为方形「—」代码板；domain
`COUNTRY_DEFS` / `matches_alias` 又是第二份地区解析。② **自底向上收口**：生成器从同一 catalog
同时写 Iced 字节表与 contract 码表；`NodeRegion::Catalogued(&'static str)` 承载清单码，只有
`XX-01` / `XX 01` / `[XX]` 等节点编号形态触发，普通英文词不会误判；命名 `GeoRegion` 只保留本地化
名称与自然别名。domain `normalize_country_code` / `extract_country_code` 改读 `NodeRegion`，删除私有
`matches_alias`，`COUNTRY_DEFS` 降级为显示词。③ **硬门**：`flag-plate-guard.py` 新增契约码表等式、
258 码覆盖测试与 domain 单 owner 三条判据，自测 **9/9**、enforce 0；一条 planted「domain 恢复私有
别名匹配器」实测会咬。④ **证据（L）**：`cargo fmt --all -- --check`、四包 lib nextest
**1710/1710**、四包 Clippy `--lib -D warnings`、`cargo check -p infiltrator-iced -p infiltrator-slint
--all-targets`、生成器 fresh、import/line/typed-state/implicit-state/doc/closure 全 0。⑤ **待验证范围**：
统一批次复跑全仓 nextest/clippy、结构门动态全腿与 `resolve_surface_evidence.py`；含 `PT` / `MX` / `NZ`
等新增地区名的 Slint/Iced standard/compact 真实像素回执与整批重采尚未做，本条不办结、不声称像素已验收；
本批不改旗资产几何、容器形状或已发布 fixture，4:3 直角与零圆角规则保持。

| 项目 | 证据 |
| --- | --- |
| 根因 | `CPPARITY-006` 缺少跨层可消费的 view/column/preference 真源；UI 直接补 list/table 控件会造第二份状态 |
| 上游真源 | pinned ClashParty `72af7d82` 的 `connectionViewMode` / `connectionTableColumns` 与 `.evidence/wip/b188-clashparty-parity-recon.md` |
| owner 链 | `infiltrator-contract::connection_view_preference` → `infiltrator-presentation::connection_view_projection` → 后续 UI/持久化/CommandIntent 切片 |
| 本地证据 | `cargo fmt --all -- --check`、两包 lib nextest **995/995**、import 0、typed-state 0、implicit-state 23/0/0、doc-governance OK、closure 8/8 |
| 诚实边界 | 零 UI/像素/wire/snapshot 变化；Iced 尚未消费模型；不触发 capture；全仓统一验证与 UI 截图认证仍未收口 |

## 12.88 仪表盘文案从数据字段回到共享词表（本批证据切片，不新增待验证条目）

| 项目 | 证据 |
| --- | --- |
| 根因 | b222 真实英文仪表盘像素的 `峰值 / 累计 / 普通线路` 来自 `dashboard_hero_projection.rs` 预拼中文数据字段，不是 Slint `@tr` 目录缺词 |
| 上游真源 | pinned FlClash `be847366` 的 `trafficPeak` / `trafficTotal` 词形与 `docs/reference/flclash-desktop/flclash-desktop-dashboard.png` 逐项对照 |
| owner 链 | `IpUsageType::copy_key()` → typed `QualityObservation` / 纯数值 waveform → shared 双 PO 9 个 msgid → Slint/Bevy UI 边界翻译 → `DashboardFacts` / `CAPTURE_LOCALE` → i18n/freshness 判据 |
| 本地证据 | Slint/Bevy `cargo check`、四包 lib nextest **1092/1092**、`i18n total=0`、Python **374/374 + 69/69**、freshness **8/8**、fact-row **6/6**、空间 211 帧 0 违规、结构门 **194 腿 / 1 红 / findings=0** |
| 发布回执 | `20261112T152845Z_a694539708a1_dirty_4105135`（211/211，523s），英文 marker 实测 `Quality not observed` / `Peak 2.1 MB/s` / `Total 1.60 GB` |
| 诚实边界 | Bevy 192 帧像素、外部 Bevy 身份红腿、Iced/ClashParty typed connection view、Android/Windows/macOS/aarch64 与全仓统一验证批次仍未收口；本批不办结任何 task、不改 points 分母 |

## 12.87 Slint 编译器驱动文案全部回到共享 PO（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `I18NCAT-001` | `Integrated` / P1（b221 实测立项，b222 交付，待统一批次办结） | 3 | `infiltrator-shared` 双产品 PO（98 条）+ `i18n-guard.py` / `slint_tr_catalog_debt.json`（全覆盖判据）+ `infiltrator-slint`（`AppWindow` 标题读回 / `CAPTURE_LOCALE` / 211 帧矩阵）+ `receipt-freshness-guard.py` / `sidebar-expansion-owner-guard.py` / `slint-dock-material-guard.py` | `I18NNAV-001`（过去佛 §12.86）、`FLPARITY-048`（标签截断事实）  [release: 0.70] [surface: slint] [class: feature] |

**`I18NCAT-001` 全部 `@tr` 文案由共享产品目录发布（b222 交付，3 pt / P1 / `Integrated`）**：

① **真正找到的问题**：b221 的真实 `sidebar-locale-en-standard` 像素同时出现英文 rail 与中文
卡片文字（`峰值/累计/内网 IP/服务状态/内存信息` 等）。扫描 60 份 `.slint` 得 411 个唯一
`@tr` msgid，其中 98 条（96 条 CJK、2 条通用词）不在 `en-US` / `zh-CN` 两份产品 PO；
Slint 编译器在英文 locale 只能回退中文 msgid。这是「编译器驱动文案没有共享目录身份」，
不是导航投影的局部漏词。
② **上游求同、存异实现**：pinned FlClash v0.9.3 `messages_en.dart` 用 typed l10n key 发布
`Dashboard/Tools/Resources/Status/Recent requests/DNS queries` 等词；本仓不复制 Flutter
资源表，而在 `infiltrator-shared/locales/product` 的同一份 PO 裁决 98 条词形。两份目录各
555 → 653 条、零重复；中文 `msgstr` 保留 `msgid`，英文译文通过 `check_product_catalogs()`
与新增 `@tr` 判据证明零 CJK。Rust `Lang` 与 Slint bundled translations 同时消费该目录，
没有 UI 侧硬编英文或第二套 locale key。
③ **门禁**：`i18n-guard` 删除只覆盖四个 top-title 的旧入口，把 `check_slint_tr_catalog()`
升级为全量 411 个 msgid 必须在双 PO 且英文译文无 CJK；`check_slint_tr_debt()` 只允许空清单；
`slint_tr_catalog_debt.json` 从 98 条清零。`test_i18n_guard.py` 14/14，含缺词、英文回退中文、
新增漏词与台账复辟 planted；`--self-test` / `--mode enforce` 均 0。
④ **回放真实页面文字**：`AppWindow` 把 `PageTitles` 解析出的桌面标题、手机标题与 typed
网络模式发布为只读回执属性；capture marker 新增 `CAPTURE_LOCALE`，从同一窗口读回并 hex
UTF-8 编码，不复制文案。矩阵新增 overview/settings × 双语言 × standard/compact 共 8 帧，
203 → **211** 帧；`receipt-freshness-guard` 在所有 12 张 locale 帧核对 `CAPTURE_NAV`，
再对 8 张页面帧核对 `CAPTURE_LOCALE`，planted「英文 rail + 中文手机标题」实测会咬；
`sidebar-expansion-owner-guard` 与 `slint-dock-material-guard` 同步 211 帧口径。
⑤ **像素与证据（L）**：`i18n-guard --self-test` / `--mode enforce` `total=0`、定向 Python
14/14、freshness 7/7、sidebar-owner 11/11、dock-material 9/9、`cargo check -p infiltrator-slint
--features gpu-skia,capture-tools --bin infiltrator-slint`、fmt、定向 nextest **1068/1068**；
最终发布批 `20261112T141930Z_e4a19d53e5d5_dirty_3729570`（**211/211**，471s，binary sha256
`3bea0eed…`，source fingerprint `cf0fbdcd…`），`space_utilization --surface slint --enforce`
211 帧 violations=0、`receipt-freshness 0`、`screenshot-identity` 仅另一会话 Bevy 别名红、
Slint 别名 22 条新鲜；整门 **194 腿 / 1 红 / findings=0**，见 [TODO.md](../TODO.md) b222 与八问。
⑥ **待验证范围**：统一批次复跑 `--workspace` nextest/clippy、结构门全腿与
`resolve_surface_evidence.py`；Iced/Bevy/Android 的本批业务模型无变化，Bevy 像素与测试
fixture 仍由另一会话持有，本批不重采、不碰。新英文页面帧另量到 `峰值/累计/普通线路`
等中文由共享 presentation 把标签拼进数值字段造成，不是 `@tr` 缺词；该跨表面数据文案
owner 缺陷留独立切片自底向上收口，本批不声称其已本地化。

## 12.92 ClashParty 连接表格形态第一次真的落到像素（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `CPPARITY-006-UI` | `Integrated` / P1（b238 实测立项并交付 UI 消费片，待统一批次办结） | 3 | `infiltrator-domain::connection_view`（`RatedConnection` 转发补齐）→ `infiltrator-presentation::connection_view_table_projection`（表头 / 单元格 / 表投影 + em 宽裁剪）→ `infiltrator-iced`（`connections_table.rs` + 页面按读回分支 + 两个控件按形态挂载）→ `scripts/quality/iced-connection-view-guard.py` 读回消费判据 + contract/scenario 锚点与 standard/compact 双视口真实像素回执 | `CPPARITY-006`（过去佛 §12.89）、`CPPARITY-CLOSED-UI`（现在佛 §10.13.1）  [release: 0.70] [surface: iced] [class: evidence] |

**`CPPARITY-006-UI` 连接页的形态读回第一次真的被页面正文消费（3 pt / `Integrated`）**：

① **真正找到的问题**：b224–b230 铺好了 typed 底座（契约 `ConnectionViewPreference` + 22 列闭集 +
`ConnectionViewIntent`、Core 持久化与权威读回、presentation 22 列 semantic ID、Iced 只读控件与 typed
意图通道），但**页面正文从不读形态**：点「表格」按钮与 22 个列复选框都会把意图送到 Core、落盘并读回
`state.diag.connection_view`，而页面只画卡片列表——两种形态像素逐字相同，22 列一个都不显示。既有门禁
`iced-connection-view-guard.py` 只查控件是否发出 typed 意图，`iced-dead-input-guard.py` 只咬
`Message::Noop`，**「读回不被消费」这一整类缺陷穿过全部门禁**；pinned ClashParty `72af7d82` 的
`connection-table.tsx:202-220, 254-289, 325` 有 12 列默认集、列宽拖拽、点击排序与 sticky 表头，
本仓此前一个也没有。② **自底向上收口**：**domain** `RatedConnection` 只转发 9 个访问器（network /
source ip / source port / dns mode / rule payload 全部落回 trait 默认空值，经 rated 包装读到的消费者拿到
的是空事实而不是事实）→ 补齐 6 个转发 + 一条「rated 行保留其行的每一个事实」回归；**presentation**
新增 `connection_view_table_projection`（typed 表头：列身份 + semantic ID + 宽度档 + 语气档 + 契约
`support()`；typed 单元格：Text / Live / Status / Unavailable；列宽与语气一处发布，视图只映射三个宽度类
与四个语气档；内核不发布的 4 列一律 `Unavailable` 且永不猜测；`ellipsize()` 按共享 `text_width_em` 的
em 宽裁剪并留省略号，全角字符计两倍）；**Iced** 新增 `connections_table.rs` 按投影画表（表头与表体共用
一条横向滚动、纵向滚动在表体内），页面按读回 `mode` 分支（Table 画表 / List 画卡片），列选择器只在表格
形态挂载、分组控件只在列表形态挂载（两个控件都不再是点不动的死控件），已关闭页签对「建立时刻」给诚实
未知（关闭记录只发布关闭时刻，不发布建立时刻）。
③ **门禁与证据（L）**：`iced-connection-view-guard.py` 新增 5 条读回消费判据（页面必须读形态读回 / 必须
渲染共享表投影 / 列选择器与分组控件必须由共享形态规则挂载 / 表模块不得重建列注册表 / 表模块不得自己读
偏好读回）+ 5 项 planted 负例，自测 **10 → 15/15** + enforce 0；domain **643/643**、presentation
**1057/1057**、Iced **568/568**；三包 Clippy `--all-targets -D warnings` exit 0（`unused_imports` 单项放宽：
并行 b234 会话 `navigation_capability.rs` WIP 的 2 个未用导入，非本批文件）。
④ **像素与门（L）**：b238 修好读回消费后**实拍立刻暴露三条排版缺陷**——列选择器在筛选行里换行成 4 行把整页挤没、
建立时间是原始 ISO 串顶满一列、单元格文字溢出到邻列；b239 一次收口：列选择器独立成一条横向滚动的窄带（只占一行）、
presentation 把建立时间格式化成 `MM-DD HH:MM:SS`、单元格固定宽并裁剪。Iced 整批重采 **194/194**（413s，
`20261113T025220Z_be5c79bbe469_dirty_3957778`，binary sha256 `f8b2b708…`），新增
`connections-table-standard` / `connections-table-compact` 两帧（矩阵第 9 列 `connection_view_mode` 由 demo
经 owner 读回读入）；`space_utilization --surface iced --enforce` **194 帧 violations=0**（两帧未用留白
**0.4% / 0.5%**）、`receipt-freshness 0`、`screenshot-identity` 唯一红腿仍是并行会话的 Bevy 别名。
⑤ **上游交互面（b240 补齐）**：pinned FlClash `lib/features/connection/tracker_info_table.dart` 的连接表把**出站**渲染成 tonal chip，按下即按该代理过滤（`RecordFilter(RecordFacetKind.proxy, exit)`）；本仓原链路列是纯文本。b240 让 presentation 发布 typed `ConnectionTableCell::Chain { outbound, rest }`，Iced 把出站渲染成可点胶囊（共享 `style_chip` 样式），按下即发 typed `UpdateRuntimeConnectionFilter`，共享查询折叠本就含链路词 → 零 core 改动同语义；守卫新增该判据 + 1 项 planted 负例（自测 **15 → 16/16**）。**存异**：上游列集按宽度增删、窄窗把上下行合成 traffic；本仓列集是**用户持久化偏好**（契约 22 列闭集），故不按宽度丢列，代价是表格横向滚动；上游的**时长**列用客户端时钟，本仓禁止视图读本地时钟，该列在 owner 发布观察时刻前诚实缺席。
⑥ **上游最后一列与它背后的 core 缺口（b241 补齐）**：pinned FlClash 的 live 连接表末列是**时长**
（`duration`，宽 80，muted），值由 `trackerDurationText(DateTime.now().difference(info.start))` 算出
（秒 / 分（十分钟以下一位小数，以上取整）/ 时）。b240 把这一列记成「等 owner 发布观察时刻」的诚实缺席；
b241 顺着这句话往下挖，挖到真正的缺口不在 UI——**观察连接的那一刻根本没有被发布**：ports 的
`ConnectionObservationSnapshot` 只带 scope / revision / snapshot，没有 instant，于是任何要回答「这条连接活了
多久」的消费方只能自己读钟（`ClosedConnectionsApplication::observe` 就是 `Utc::now()`），第二套时钟由此产生，
同一次观测在不同消费方读出的年龄还会彼此漂移。b241 自底向上补齐：**domain** 新增 typed
`ConnectionObservationInstant { Observed { at }, Unobserved }` / `ConnectionDuration` / `ObservedConnections`
（行与观察时刻同属一个事实），并把私有 start 解析器提为唯一一份 `parse_connection_start`；`ConnectionView`
新增 `view_duration()`、`RatedConnection` 转发它（否则 rated 行会把它吃掉）、`ClosedConnectionSnapshot` 实现它；
**application** 新增 `observation_clock::accepted_at()`（Core 里唯一读墙上时钟的地方）与 typed
`AcceptedConnectionObservation`（owner 的行 + Core 接受它们的时刻），`snapshot()` 与 `stream()` 都发布它，
关闭记录 owner 也改用同一个 Core 时钟；**contract** 新增 `ConnectionColumn::Duration`（闭集 22 → **23**，
wire `duration`，`support()` = Reported，**不进默认列集**——上游 live 表没有「建立时间」列，两种写法回答同一个
问题，本仓让读者选一种而不是同时挂两列时间）；**shared** 新增 `connection.column.duration` 中英文案与
`elapsed_time::format_duration_ms`（秒 / 分 / 时，单位不随语言变，与字节单位同理）；**presentation** 的表投影多
一个 typed 观察时刻参数（活着的行按「观察时刻 − 该行发布的 start」，关闭的行按该行自己发布的 `duration_ms`，
都没有就是诚实未知而不是 0 秒）；**Iced** 的 `state.diag.connections` 换成 typed `ObservedConnections`，
demo 与 capture fixture 用**固定**观察时刻保证像素可复现，capture 矩阵第 10 列 `connection_columns` 让每一行
向 owner 读回请求它要渲染的列集。**求同**：上游有这一列、写法三档一致；**存异**：上游用客户端时钟并固定末列，
本仓用 owner 发布的观察时刻、并把它做成读者可勾选可排序的第 23 列。**门禁**：守卫新增「视图不得自读墙上时钟」
判据 + 1 项 planted 负例（自测 **16 → 17/17**）。**证据（L）**：七包 nextest **2590/2590**、Iced **663/663**、
全仓 `cargo clippy --workspace --all-targets -- -D warnings` exit 0、整批重采 **194/194**、
`space_utilization --surface iced --enforce` **194 帧 violations=0**、`receipt-freshness 0`；两帧表格回执里
「持续时间」紧邻「建立时间」，可见 `10 min` / `7.8 min` / `4.4 min` 三档写法。**诚实边界**：Bevy / Slint /
Android 的连接页快照由并行会话持有的 composition 层发布，尚无观察时刻 → 那一侧仍无时长列，不伪造。
⑦ **待验证范围**：contract/scenario 锚点与 `resolve_surface_evidence.py` ready cells 留统一批次；Bevy / Slint /
Android 尚未消费该形态，不声称任何跨表面结论；全仓 `--workspace` nextest 与结构门动态全腿留统一批次。
本条保持 `Integrated`，不办结。

## 12.93 紧凑视口下连接表把表格还给读者（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `CPPARITY-008-UI` | `Integrated` / P1（b242 实测立项并交付 UI 消费片，待统一批次办结） | 2 | `infiltrator-presentation::connection_page_chrome`（控件带 / 堆栈 / 页面 chrome 折行规则的唯一 owner）→ `infiltrator-iced`（连接页只消费 owner；紧凑档页签 / 形态 / 断开筛选并成一行、流量摘要并进标题栏带、列选择器标题并进横向滚动条带）→ `scripts/quality/iced-connection-view-guard.py`（owner 消费判据 + planted 负例）+ standard/compact 双视口真实像素回执 | `CPPARITY-006-UI`（过去佛 §12.92）  [release: 0.70] [surface: iced] [class: evidence] |

**`CPPARITY-008-UI` 720×480 视口里连接表一行都看不见（2 pt / `Integrated`）**：

① **真正找到的问题**：b241 整批重采后逐帧复核 `connections-table-compact`（720×480）发现，从标题栏到
「连接视图」列选择器带**全是控件**——流量徽章、排序分段控件、页签、筛选框、形态切换、空闲超时、
清理按钮、列选择器带共 **9 条带**，表格表头落在 480px 窗口之外，读者在紧凑视口**一行业务数据都
看不到**；而 `space_utilization --enforce` 判 0 违规，因为判定器量的是**页身盒与尾部地面**，看不见
折叠线以下还有多少内容——**「主内容整体落到折叠线以下」这一整类缺陷穿过全部门禁**。

② **对标上游找到的根因**：逐行读 pinned FlClash `lib/views/connection/requests.dart` 的 `Scaffold`，
上游把**页签（`titleMenuItems`）、搜索（`searchState: AppBarSearchState`）与动作（`iconActions`）全部
放进 AppBar**，`body` 里**只剩表格**（`RecordTableFrame<TrackerInfo>`）；本仓把同样的事实摊成页身里
9 条控件带，页身要自己跟控件抢高度——这就是紧凑档先崩的原因，也是标准档仍有 8 条带的原因。

③ **自底向上收口**：**presentation** 新增本批唯一 owner `connection_page_chrome`——typed
`ConnectionControlBand`（页签 / 分组 / 搜索 / 形态 / 断开筛选）、`ConnectionControlStack`（控件带按
共享阶梯 `ViewportTier` 排成几行）、typed `ConnectionTrafficPlacement { OwnRow, HeaderBand }` 与
`ConnectionChooserPlacement { TwoRows, OneRow }`、`connection_page_chrome(tier)`；**两条挂载规则**
（`grouping_control_mounted` / `column_chooser_mounted`）此前住在 **Iced 视图里**（守卫文案却写着
「shared morphology rule」），本批**迁回 owner**，视图不再私藏业务规则。**Iced** 连接页改为只消费
owner：紧凑档页签 / 形态 / 断开筛选并成一行、流量摘要并进标题栏带、列选择器标题并进横向滚动条带；
视图里**再无 `is_narrow()` 分支**、**再无本地挂载规则**。

④ **像素与门（L）**：紧凑帧从「0 行表格」变为**表头 + 2 行完整数据**（`08-29 15:22:14 | 7.8 min |
TCP | www.youtube.com:443` 与 `08-29 15:27:49 | 2.2 min | UDP | store.steampowered.com:44`）；
presentation nextest **429/429**、Iced **663/663**（合计 **1092/1092**）、两包 Clippy `--all-targets
-D warnings` exit 0（`unused_imports` 单项放宽给并行 b234 会话 WIP 的 2 个未用导入）、守卫
**17 → 25/25** + enforce 0（新增「页面必须消费共享控件栈 / 不得自排控件栈 / 不得自持挂载规则 /
必须消费共享页面 chrome / 列选择器必须吃发布的 placement」5 条判据 + 8 项 planted 负例）。

⑤ **诚实边界**：本批只收口**紧凑档**；标准档仍是 8 条控件带 + 表格，与上游「页身只留表格」的差距
据实登记为 `CPPARITY-009-UI`（3 pt）；判定器看不见折叠线以下这一类缺陷据实登记为 `SPACEUTIL-019`
（2 pt）；全仓 `--workspace` nextest/clippy、结构门动态全腿与 `resolve_surface_evidence.py` ready
cells 留统一批次；`screenshot-identity` 唯一红腿仍是并行会话未提交的 Bevy 别名。

## 12.94 一次整批该交多少帧收归 canonical 矩阵一处（1条待验证）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `SPACEUTIL-023` | `Integrated` / P1（b245 续实测立项并交付，待统一批次办结） | 2 | `scripts/parity/matrix_size.py`（新唯一真源）+ `scripts/parity/space_utilization.py`（`published_run()` / `published_scenario_count()`）+ `scripts/quality/receipt-freshness-guard.py` + `scripts/quality/slint-dock-material-guard.py` + `scripts/quality/capture-corpus-integrity-guard.py::matrix_size_findings()` | `SPACEUTIL-021`（本条做掉它 a) 的常量半）、`GAP-7.7`（同一台架的发布完整性）  [release: 0.70] [surface: slint] [class: feature] |

**`SPACEUTIL-023` 三处各自记「满额是 211」：两处会静默失认新整批，一处只信批次开跑前的自我声明（b245 实测立项并交付，2 pt / `Integrated`）**：
① **真正找到的问题**：判定「哪个运行目录算一次整批发布」这件事被三个消费者各自实现了一遍，三份都不对。
(a) `FULL_MATRIX_SIZE = 211` **手打在两个文件里**（`receipt-freshness-guard.py`、`slint-dock-material-guard.py`），
第三个 `space_utilization.py::scenario_count()` 不用常量，而是取**所有历史批次里声明过的最大数**反推。
矩阵一旦按 `SPACEUTIL-021` 的要求加长，前两处会立刻把**新整批判成「不是发布」**：`latest_run()` 返回 None，
判定器打印「no published full-matrix batch」之后**返回 0（绿）**——一条像素腿在无人察觉时不再跑；
第三处更糟：一次开跑即被杀掉的批次会把它声明的数字永久留在历史里，此后**任何**批次都再也凑不满那个数。
(b) 同一把尺子的第二个洞：`space_utilization.published_run()` **只比对 `capture-metadata.txt` 里的
`scenario_count`**，而该值是采集脚本在**第一帧之前**写的。在 `.evidence/captures/slint/` 实扫到
**4 个**这种成对残批：声明 199 / 实际完成 23、声明 199 / 完成 72、声明 199 / 完成 197、声明 1 / 完成 0。
最小复现（完好 211 行整批 + 一个声明 211 却只完成 1 行的较新残批）实测：旧实现**挑中那个 1 行的残批**，
即判定器拿一帧像素去判 211 帧的账。`receipt-freshness-guard` 早在 b183 就因同类事故改成读实际完成行数，
这条经验没有回流到判定器。
② **收口（先唯一真源，再迁全部消费者，不留双轨）**：新增 `scripts/parity/matrix_size.py::matrix_scenario_count(surface)`，
从 canonical 矩阵文件读非空场景行；空矩阵或缺表头**报错而不是返回 0**（返回 0 会让所有消费者认为「零帧也算满额」）。
三处消费者同批改读它，`space_utilization.published_run()` 另加 `required` 形参供合成测试使用；
同批删掉 `LEGACY_MATRIX_SIZE = 203`——它先被 `not in (FULL, LEGACY)` 放进、再被
`if published == LEGACY: continue` 挡掉，是**永不能为真的死分支**，却会让读者以为 203 行也算一次发布；
`slint-dock-material-guard` 同批补上「读该批 manifest 实际 ok 行数」，与另两个消费者同一口径，
并删掉因此不再使用的 `facts` 读取。
③ **门禁**：`capture-corpus-integrity-guard.py` 新增 `matrix_size_findings()`——三个消费者任一**再手打**
`FULL_MATRIX_SIZE = <数字>` 即违规，任一**不再引用**共享源即违规，共享源的 surface→矩阵映射与本守卫自己的
`SURFACES` 不一致也违规。planted 自测 **9 → 10/10**，`matrix_size.py` 自身 **4/4**，共享源自测腿入结构门
（**提交态 208 → 209 腿 findings=0**；本机工作树报 211，多出的 2 条是并行会话未提交的
`navigation-capability-owner-guard`，不计入本线交付）。
④ **等价性与反证（L）**：改动前后判定读数**逐字不变**——Slint **211 帧** violations=0
（批 `20261112T213727Z_1ff41e54d1b1_dirty_2083100`）、Iced **194 帧** violations=0
（批 `20261113T061503Z_ce869d71975c_dirty_1358480`）、`receipt-freshness` 0、`slint-dock-material` 0、
`--check-export` current，且三个消费者解析到的发布批与改动前是**同一个目录**；本批零像素改动，
沿用发布回执，不伪造「身份变化」重采。反证两条实测会咬：把 `FULL_MATRIX_SIZE` 改回手打 211，
`matrix_size_findings` 立刻报；同一情形已固化为 planted 负例，不靠手工变异。
⑤ **诚实边界**：本条只交付「整批尺子」这一半。`SPACEUTIL-021` 剩下的**加长矩阵 + 整批重采 + 档位覆盖腿**
仍未做——需要能构建的 capture 二进制，而并行会话未提交的 `infiltrator-presentation` 实测仍 3 个 `E0425`
（`ConnectionColumn` / `CONNECTION_SORT_OPTIONS` / `connection_column_sort`），Bevy 经 `infiltrator-desktop`
传递依赖同挂；`--surface` 仍无 bevy（`SPACEUTIL-022`）；`screenshot-identity` 那条红腿属并行会话未提交的
Bevy `overview-dark` 像素（139704 → 111584 B，非本批文件，实测 HEAD 与工作树字节不同）；
全仓 `--workspace` nextest/clippy 与结构门动态全腿留统一批次。

## 12.114 RustSec `daemonize` 例外与 lock 漂移收口（1条待统一批次销账；b292 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0743` | `Integrated` / P1 | 1 | `deny.toml` + `scripts/quality/dependency-policy-guard.py` | `REL-0744`（四源 freshness 守卫仍需本条的 lock 事实）  [release: 0.70] [surface: infra] [class: feature] |

**`b292` 把 `tun2proxy 0.8.6` 的旧例外改成真实的 `daemonize 0.5.0` 事实（1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`deny.toml` 的 `RUSTSEC-2025-0069` 例外仍写 `tun2proxy 0.8.6`，
> 而 `Cargo.lock` 已是 `tun2proxy 0.8.7`；本地 RustSec 条目实际约束的是 `daemonize 0.5.0`
> （`tun2proxy` 的传递依赖），不是 `tun2proxy` 自身。旧理由会让下一位读者把“哪个包受约束”搞错。
> ② **收口**：把 reason 改为 `daemonize 0.5.0` 由 `tun2proxy 0.8.7` 传递引入，
> Android 服务只走 library run loop、从不调用 `daemonize`；advisory 是 `unmaintained` 且无 patched release。
> 没有改任何依赖版本、没有新增 `[patch]`、没有删除例外；`cargo tree -i daemonize --locked --target all`
> 实测链路为 `daemonize 0.5.0 -> tun2proxy 0.8.7 -> infiltrator-android`。
> ③ **证据（L）**：`cargo deny check advisories bans licenses sources` 四项全 `ok`；
> `dependency-policy-guard.py --self-test` **10/10**、`--mode enforce` finding 0。
> ④ **诚实边界**：这是例外文本与 lock 事实对齐，不证明 `daemonize` 已被替换或 advisory 已消失；
> `REL-0744` 仍需把四源 freshness 变成可复跑台账，统一批次仍需复跑全仓门禁。

## 12.115 控制器策略与权威读回 owner（1条待统一批次销账；b293 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0706a` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-ports + infiltrator-application + mihomo-config | `REL-0703`（窄端口先拆）  [release: 0.70] [surface: core] [class: feature] |

**`b293` 把控制器策略从六份实现收归一个 typed owner（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：控制器 URL/secret 在 Mihomo manager、Mihomo endpoint、sing-box adapter、
> Bevy parser、doctor 与 Desktop port-conflict 各自解析；共享 `EndpointSource` 只有 `{url,secret}`，
> `Debug` 会打印 secret；`controller_port` 在生产快照里恒 `None`，带 secret 的 doctor 探测会被 401 误判不可达。
> ② **收口**：contract 新增 `ControllerBinding`、`ControllerSecretPolicy`、`ControllerPolicy`、
> `ControllerEndpointState` 与 revisioned `ControllerEndpointObservation`；ports 新增
> `ControllerEndpointSource`，并给 `ControllerEndpoint` 加 secret-redacting `Debug`；application 新增
> `ControllerEndpointApplication`（唯一 revision 发布者）；`mihomo-config::ProfileEndpointSource`
> 一次读取同一 YAML 文档解析 URL+secret，并实现 typed observation；Mixin 的
> `external-controller`/`secret` 旁路现在在 `parse_mixin_yaml` 处拒绝，错误明确指向 controller policy owner。
> ③ **证据（L）**：`infiltrator-contract + infiltrator-application + mihomo-config` nextest
> **1495/1495**；`mihomo-config` nextest **164/164**；`infiltrator-ports` secret-redaction 用例通过；
> 三包 Clippy `--all-targets -D warnings` RC=0；`infiltrator-desktop + infiltrator-composition`
> `cargo check --all-targets` RC=0；单文件 rustfmt 通过。新增用例覆盖 loopback/域名/HTTPS/path/port 0、
> 同文档 URL+secret、Mixin 旁路拒绝、revision 单调与 source failure。
> ④ **诚实边界**：本批只收口 contract/ports/application/Mihomo；sing-box 对齐仍是 `REL-0706b`，
> doctor/Desktop/surface/Android/iOS 消费面仍是 `REL-0706c`；零 UI 布局、零像素、零 Gradle。

## 12.116 四源依赖 freshness 台账与守卫（1条待统一批次销账；b294 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0744` | `Integrated` / P1 | 2 | scripts/quality | `REL-0733`（点数复算门）、`REL-0743`（已由 b292 完成）  [release: 0.70] [surface: infra] [class: feature] |

**`b294` 把四源依赖盘点变成离线可复算台账（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：根 Cargo、Android driver lock、CI Python/action、Android 工具链四处依赖事实
> 只存在于人脑与零散脚本里；下一位执行者无法回答「这个版本是不是最新、为什么允许落后」，
> 也无法在升级后区分有意滞后与无意漂移。
> ② **收口**：新增 `scripts/quality/dependency-freshness-guard.py` 与
> `dependency_freshness_ledger.json`，逐项记录 `declared` / `lock` / `latest_reviewed`、
> 复核期限与带 owner/到期日的 allowlist；守卫完全离线，不访问 crates.io/PyPI/GitHub/Maven，
> 只校验声明、锁定、人工复核快照三者一致；允许的唯一滞后是 Gorilla/AGP 等待稳定 KGP 2.5.0 的
> `REL-0745`。守卫双腿接入 `check-structure.sh`。
> ③ **证据（L）**：`--self-test` **14/14**；unittest discover **4/4**；
> `--mode enforce` 输出 `sources=4 entries=90 allowlist=2 findings=0`，RC=0；
> `ruff check`、`git diff --check`、`bash -n check-structure.sh` 通过。
> ④ **诚实边界**：`latest_reviewed` 是人工复核快照而不是在线查询；本批没有升级任何依赖，
> 没有新增 `[patch]` 或 vendor 覆盖；`REL-0745` 的 AGP/Gradle 越线仍等稳定 KGP 解锁。

## 12.117 sing-box 控制器策略对齐共享 owner（1条待统一批次销账；b295 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0706b` | `Integrated` / P1 | 2 | singbox-api + infiltrator-desktop + singbox-driver | `REL-0706a`（已由 b293 完成）  [release: 0.70] [surface: host] [class: feature] |

**`b295` 让 sing-box 与 Mihomo 发布同一份 controller policy（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：Desktop 的两条 sing-box 生产路径都直接调用 neutral
> `SingBoxControllerConfiguration::from_profile_json`，只得到 transport 错误和私有
> `BearerToken`，没有共享 `ControllerPolicy`、认证状态或 typed `Unsupported`；
> 页面因此无法知道 sing-box 的端口与认证事实，sing-box 与 Mihomo 的负例也各自表述。
> ② **收口**：新增 `singbox-api::controller_endpoint::SingBoxControllerPolicy`，把 neutral
> transport preflight 一次映射为 contract `ControllerPolicy`（loopback binding + managed secret）
> 与 `ControllerAuthStatus`（Secured/Missing）；缺 `experimental.clash_api`、公网 bind、
> 端口 0、HTTPS/域名、非字符串 secret 全部成为 typed `ControllerEndpointState::Unsupported`。
> `SingBoxControllerEndpointSource` 实现 `EndpointSource` 与 `ControllerEndpointSource`，
> 两次读取都来自同一 workspace。Desktop 的 `singbox_runtime` 与产品切换 preflight 改为只读
> 该映射；neutral `singbox-driver` 仍保持零 `infiltrator-contract` 依赖，只承担传输预检。
> ③ **证据（L）**：`singbox-api + infiltrator-desktop` nextest **325/325**；
> 两包 Clippy `--all-targets -D warnings` RC=0；新增用例覆盖 loopback+secret、
> 无 secret、缺 clash_api、公网 bind、端口 0、HTTPS 与共享 observation。
> ④ **诚实边界**：doctor 仍用无 secret 探测、Desktop `PortConflictSnapshot.revision` 仍非 owner 发布、
> 三表面尚未消费 `controller_port`/auth，统一归 `REL-0706c`；零 UI 布局、零像素、零 Gradle。

## 12.118 启动路径与退出语义 typed owner（1条待统一批次销账；b296 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0707` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-domain + infiltrator-application | `REL-0703`  [release: 0.70] [surface: core] [class: feature] |

**`b296` 把静默启动与退出语义从 `bool` 词汇变成 typed 策略（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：生产代码 `silent_start` 零命中；`autostart` 只是散落的裸 `bool`，
> 既不能表达“隐藏窗口但连接核心”，也不能表达“核心停止时退出/托盘常驻”，更无法拒绝非法组合。
> ② **收口**：contract 新增 `StartupPresentation`、`StartupCoreBehavior`、`StartupPathPolicy`、
> `ExitSemantics`、`StartupPolicy`、`StartupPolicyIntent` 与 `StartupPolicyReadback`；
> `HideWindow + WaitForUser` 被 `StartupPathError` 显式拒绝；`StartupPolicy::validate()` 防止
> 反序列化绕过构造器。`AppSettings.startup` 以 `#[serde(default)]` 兼容旧 TOML；
> `SettingsApplication::startup_policy()` 与 `apply_startup_policy()` 持久化并返回读回。
> ③ **证据（L）**：`infiltrator-contract + infiltrator-application` startup 定向 nextest **8/8**；
> 三包 `cargo check --all-targets` RC=0；新增用例覆盖隐藏+等待拒绝、静默+连接接受、
> 持久化往返与非法 intent 不覆盖旧值。
> ④ **诚实边界**：本批只交付 Core contract/domain/application；Iced/Bevy/Slint/Android 尚未消费
> 该读回、也尚未发送 typed intent，UI 接线仍归 0.70 后续表面条目；零页面布局、零像素、零 Gradle。

## 12.119 控制器消费面收敛（1条待统一批次销账；b296 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0706c` | `Integrated` / P1 | 3 | infiltrator-core + infiltrator-composition + infiltrator-desktop + infiltrator-android + infiltrator-ios | `REL-0706a`、`REL-0706b`  [release: 0.70] [surface: android] [class: feature] |

**`b296` 把 doctor、端口冲突 revision 与设置页端口收归同一读回（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：doctor `api_reachable` 只读 `external-controller`、不带 `secret`，
> 带认证的控制器会把 401 误分类为“不可达”；Desktop `PortConflictSnapshot.revision` 恒为 1；
> `build_settings_page` 永远发布 `controller_port: None`，而认证状态却从另一条 `EndpointSource`
> 读回，端口与认证不同源。
> ② **收口**：doctor 一次读取同一 profile 文档的 URL+secret，`MihomoClient::new` 带 secret；
> mock controller 测试要求 `Authorization: Bearer test-secret` 才返回 200，证明 401 不再被误判。
> Desktop `DesktopPortConflict` 以 `AtomicU64` 发布单调 revision；`ProductSurfaceReader` 新增
> `ControllerEndpointApplication`，设置页的 `controller_port` 只读
> `ControllerEndpointObservation`，认证状态与端口来自同一 owner。Android/iOS 现有的
> `EndpointSource`/`IosBridge` 只消费共享 endpoint，不自行解析 controller YAML。
> ③ **证据（L）**：doctor 定向 nextest **26/26**；composition settings 定向 **5/5**；
> `infiltrator-core + infiltrator-composition + infiltrator-desktop` `cargo check --all-targets` RC=0。
> ④ **诚实边界**：Desktop surface reader 仍以 Mihomo endpoint source 为主，sing-box 的 surface
> 选择尚未在引擎切换时替换为 `SingBoxControllerEndpointSource`；三表面像素与 Android 交互回执
> 仍归 `REL-0712/0719`；零页面布局、零像素、零 Gradle。

## 12.120 Engine-aware backup bundle v2 契约（1条待统一批次销账；b297 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708a` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-domain + infiltrator-application | `REL-0704a`  [release: 0.70] [surface: core] [class: feature] |

**`b297` 把备份包从“字符串集合”升级为 engine-aware 精确 v2 envelope（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`BackupBundle` 没有 engine 身份、active selection、stable profile ID
> 或精确 sidecar 字节；`ProfileBackupItem.content` 是 String，非 UTF-8 sidecar 只能丢失；
> 契约只有 target/scope，没有受控 destination，也不存在 typed export/restore intent 或 capability。
> ② **收口**：domain 新增 `BackupBundle::new_for_engine`、`engine_id`、`active_profile_id`、
> `ProfileBackupItem::{profile_id,sidecar_bytes_b64,metadata}` 与 v2 canonical digest；
> v1 导入先按旧 digest 验证，再迁移为 v2（engine 留空，绝不猜引擎）。ZIP 写出 `bundle.json`
> 保留完整 v2 envelope。contract 新增 `BackupDestination`（拒绝绝对路径、URL、drive letter、
> traversal、空段与非法字符）、`BackupExportIntent`、`BackupRestoreIntent`、
> `BackupRestoreCapability`，并给 `BackupBundleHeader` 增加 optional `engine_id`。
> ③ **证据（L）**：domain backup tests **33/33**（含 v1→v2 迁移、engine/active/sidecar 往返）、
> contract destination 用例通过、application v2 export/decrypt 用例通过；
> `contract + domain + application + core` backup 定向 nextest **31/31**；
> 四包 Clippy `--all-targets -D warnings` RC=0；`cargo fmt --check` 0；
> presentation/iced/desktop 与 bevy/slint `--all-targets` check 均 RC=0。
> ④ **诚实边界**：生产 `BackupRestorePort` 仍是 `0708b`；UI 仍可构造旧 bundle，`0708d/e`
> 才会删除伪流程；本批不写持久化事务、不改 Desktop/Android 组合、零像素、零 Gradle。

## 12.121 生产 backup/restore adapter 与可回滚 journal（1条待统一批次销账；b298 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708b` | `Integrated` / P1 | 3 | infiltrator-core + infiltrator-ports + infiltrator-application | `REL-0708a`  [release: 0.70] [surface: core] [class: feature] |

**`b298` 让备份恢复第一次有生产 adapter，而不是只有测试 fake（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`impl BackupRestorePort` 全仓只有 `FakeBackupPort`；旧
> `core/backup_io.rs` 是 legacy `/configs` 布局、逐文件写且失败会留下半恢复状态；
> `settings_io::save_settings` 直接 `write`，不是原子替换。
> ② **收口**：新增 `FileBackupRestorePort`：capture 走 `ProfileStore::list_profiles` +
> `load_workspace` + `get_profile_metadata`，settings 走 `SettingsStore`，mixin 走显式注入路径；
> `ConfigOnly` 恢复先写 `ConfigJournal`，settings 保存 + mixin 原子写，失败时按 journal 回滚；
> 启动时先恢复遗留 journal。`FullData` 继续 typed `Unsupported`，绝不逐 profile 假原子。
> local delivery/fetch 只接受受控相对路径并原子写；WebDAV 返回 typed `Unsupported`。
> 同批把 `save_settings` 改为 temp + `sync_all` + rename。
> ③ **证据（L）**：`infiltrator-core` backup_restore_port 定向 nextest **3/3**
> （ConfigOnly 往返、settings 中途失败回滚、路径穿越拒绝）；`infiltrator-core` Clippy
> `--all-targets -D warnings` RC=0；`cargo fmt --check` 0。
> ④ **诚实边界**：FullData 仍明确不支持；Desktop/Android 组合、UI typed intent、真实 WebDAV
> 与三表面回执分别归 `0708c/d/e`；零像素、零 Gradle。

## 12.122 Desktop surface 备份读回接入（1条待统一批次销账；b299 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708c1` | `Integrated` / P1 | 2 | infiltrator-desktop + infiltrator-composition + infiltrator-application | `REL-0708b`  [release: 0.70] [surface: host] [class: feature] |

**`b299` 让 Desktop 页面第一次拿到真实备份读回（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`ProductSurfaceReader` 早就有 `backup_restore` 字段和
> `SurfaceSnapshot.backup_restore` 投影，但 Desktop 组合从未调用 `with_backup_restore`，
> 所以设置页永远读到默认 `Idle`；`CommandApplication` 也没有备份 owner 字段。
> ② **收口**：`product_surface_reader` 用同一个 `ProfileApplication.store()`、
> `FileSettingsStore` 与 `home_dir()/mixin.yaml` 构造 `FileBackupRestorePort`，
> 再注入 `BackupRestoreApplication`；`CommandApplication` 增加可选 owner 字段与
> `with_backup_restore`/`backup_restore_application()` 供下一步同一实例接线。
> ③ **证据（L）**：`infiltrator-application + infiltrator-desktop` `cargo check --all-targets` RC=0；
> `infiltrator-desktop` surface 定向 nextest **6/6**。
> ④ **诚实边界**：本批只接 Desktop surface；command owner 仍是可选字段未注入，
> Android owner operation/readback 未扩展，UI 仍走旧伪流程；这些合并为 `REL-0708c2`。

## 12.123 Desktop command 与 surface 共享备份 owner（1条待统一批次销账；b300 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708c2` | `Integrated` / P1 | 1 | infiltrator-desktop + infiltrator-composition + infiltrator-application | `REL-0708c1`  [release: 0.70] [surface: host] [class: feature] |

**`b300` 把备份 owner 收成 Desktop 单实例，并接上 typed command（1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：surface reader 与 command application 各自构造依赖，
> 备份 owner 没有跨两者共享的注入点；`CommandIntent` 也没有 typed export/restore。
> ② **收口**：`SurfaceEngines` 新增 `backup_restore`，`MihomoRuntime::assemble_product`
> 只构造一次 `BackupRestoreApplication`；surface reader 与 `desktop_command_application`
> 都消费同一实例。contract 新增 `ExportBackup`/`RestoreBackup` intent；
> application 新增 `export_intent`/`restore_intent`；dispatch 在缺 owner 时 typed unsupported，
> 成功/失败 receipt 映射为 `Result`。capability route 归 `LocalOnly`，wire 名为
> `export_backup`/`restore_backup`。
> ③ **证据（L）**：`infiltrator-contract + infiltrator-application + infiltrator-desktop`
> `cargo check --all-targets` RC=0；Desktop surface 定向 nextest **6/6** 先前通过；
> 本批新增命令路径已由编译穷尽匹配覆盖。
> ④ **诚实边界**：Android `AndroidOwnerOperation` 与 IPC readback 仍归 `0708c3`；
> Iced/Bevy/Slint 仍走旧伪流程，归 `0708d/e`；零像素、零 Gradle。

## 12.124 Iced 备份伪流程删除与 typed command 接入（1条待统一批次销账；b301 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | --- | --- | --- |
| `REL-0708d` | `Integrated` / P1 | 2 | infiltrator-iced + infiltrator-application | `REL-0708c2`  [release: 0.70] [surface: iced] [class: feature] |

**`b301` 删掉 Iced 的“假导出/假导入”，改发 typed intent（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`ui_wave3.rs` 把 `ProfileInfo.path` 当 profile 内容、
> settings/mixin 传空串、写死 `env::temp_dir()/infiltrator_backup.encpkg`，
> 导入只解密并 toast，从未调用生产恢复；视图还保存 `last_exported_path`。
> ② **收口**：Iced 导出/恢复只构造 `BackupExportIntent`/`BackupRestoreIntent` 并发
> `CommandIntent::{ExportBackup,RestoreBackup}`；新增 `CoreApplication::execute_local`
> 允许 LocalOnly 命令在无活核心时运行。删除 `EncryptedBackupState.last_exported_path`、
> 视图反馈路径、UI 内 bundle 构造/文件读写/加解密；恢复 scope 暂用 `ConfigOnly`
> （`FullData` 仍是后端 typed Unsupported）。
> ③ **证据（L）**：`infiltrator-application + infiltrator-iced` `cargo check --all-targets` RC=0；
> Iced 定向 nextest **1/1**；生产 Iced 源内 `infiltrator_backup`/`env::temp_dir`/
> `BackupBundle`/`ProfileBackupItem`/`encrypt_verified_bundle`/`decrypt_and_verify_bundle` 零命中
> （`desktop_composition` 的日志 temp fallback 与备份无关）。
> ④ **诚实边界**：Bevy/Slint 尚未接备份入口，归 `0708e`；Android owner 归 `0708c3`；
> 真实 UI 像素/交互回执未采；零 Gradle。

## 12.125 Android owner typed backup export/restore/snapshot（1条待统一批次销账；b302 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708c3` | `Integrated` / P1 | 1 | infiltrator-android | `REL-0708c2`  [release: 0.70] [surface: android] [class: feature] |

**`b302` 把 Android owner IPC 接到共享 backup 单实例（1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`AndroidOwnerOperation` 只有 profile/settings/rules/app-routing/WebDAV，
> Android UI 无法通过 typed IPC 触达生产 `BackupRestoreApplication`；若每次操作都新建应用，
> `BackupRestoreSnapshot` 的 last receipt / available bundles 会随调用丢失。
> ② **收口**：新增 FFI DTO `AndroidBackupScope`、`AndroidBackupDestinationKind`、
> `AndroidBackupResult { status, snapshot_json }`；`AndroidOwnerOperation` 新增
> `BackupSnapshot`、`BackupExport { destination, path, scope, passphrase }`、
> `BackupRestore { destination, path, scope, passphrase }`；`data_mutation` 为
> snapshot=ReadOnly、export/restore=CommitRegardlessOfOutcome；`AndroidOwnerDataDomain`
> 新增 `Backup`，snapshot/readback 同步扩展。`wire.rs` 把 kind+path 映射成受控
> `BackupDestination`（绝对路径/URL/traversal 在 contract 构造处拒绝），export 调
> `export_intent`、restore 调 `restore_intent`、snapshot 调 `snapshot()`；
> `snapshot_json` 是权威 `BackupRestoreSnapshot` 的 pretty JSON。`host_support` 新增
> `backup_restore_application()` 单实例（`OnceLock`），复用
> `build_config_manager().shared_engine_profile_store()` + `FileSettingsStore::for_current_home`
> + `home/mixin.yaml`，不建第二份 store。失败映射：PassphraseTooShort→InvalidInput、
> WrongPassphraseOrAuthTag→Auth、IncompatibleSchemaVersion→NotSupported、
> DeliveryFailed→Io、其余→InvalidState。
> ③ **证据（L）**：`cargo check -p infiltrator-android --all-targets` RC=0；
> `cargo clippy -p infiltrator-android --all-targets -- -D warnings` RC=0；
> `cargo nextest run -p infiltrator-android` **222/222**，含新增
> `backup_owner_dispatches_typed_export_restore_and_snapshot`（snapshot Idle 读回、
> ConfigOnly export、settings 恢复、错口令 typed Auth、绝对路径 typed InvalidInput、
> revision 单调 +1×4）以及序列化/穷尽匹配测试与
> `every_owner_operation_is_exhaustively_registered_and_dispatched` 守卫。
> Kotlin 消费面 `readbackStatus` 的 `when` 均带 `else`，新增变体不破坏编译。
> ④ **诚实边界**：`FullData` 仍是后端 typed `Unsupported`；WebDAV delivery 仍 typed
> `Unsupported`；`available_bundles` 只在进程内累积，未做持久化索引；零 Kotlin/Gradle
> 实机回执，Android 三 flavor 仍归 `REL-0719`；Bevy/Slint 消费仍归 `REL-0708e`。

## 12.126 1.0-RC 基线冻结与三件预发布物料（2条待统一批次销账；b276 冻结 + b303 物料）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `PUB-006.12` | `Integrated` / P1 | 1 | release（七个中性 crate 独立 `1.0.0-rc.1` 基线冻结） | —  [release: 1.0.0] [surface: infra] [class: feature] |
| `REL-0722` | `Integrated` / P1 | 2 | release（校验和清单 + GPG 签名草案 + RC 预发布说明） | `PUB-006.12`  [release: 0.70] [surface: infra] [class: feature] |

**`b303` 三件物料落地（`REL-0722` 2 pt / `PUB-006.12` 1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`publish_chain.py --mode checksums` 只按 `ORDER_GATE_SIGNATURES`
> 分类，不识别 `dirty-tree`；本仓按纪律不提交，工作树始终未提交，`cargo package` 默认拒绝，
> 于是 checksums 模式在本仓根本跑不出清单。三件物料（校验和、GPG 草案、RC notes）此前
> 全仓 0 产物。
> ② **收口**：`publish_chain.py` 新增 `--allow-dirty`（显式演练开关）并改走
> `neutral-release-guard.classify_failure` 的 typed 分类（`dirty-tree` / `order-gate` 不再
> 误判为 `packaging-failure`）。新增 `release/`：`checksums.json`（逐 crate SHA-256 +
> 文件清单 + 发布序状态）、GPG 签名草案（签名身份/流程/验证，不伪造真签名）、
> RC 预发布说明、目录索引 README（复算入口与边界）。
> `doc-governance-guard` 新增 `release/` L3 作用域，发布生态文档增加指针。
> ③ **证据（L）**：`publish_chain.py --self-test` PASS；`--mode checksums --allow-dirty`
> RC=0，`lurker-core-contract` 真实打包（SHA-256 `2f03c1a4…`、32 个文件），其余六个
> 按序门报 `order-gate`（前序 neutral 依赖未上架，非缺陷）；`py_compile`、
> `doc-governance`、`closure 8/8`、`todo-points-census`、`git diff --check` 全绿。
> ④ **诚实边界**：全链校验和须在按序发布后重跑补全；真实 GPG 签名与 crates.io 上架回执
> 仍属用户材料（`PUB-006.5`）；本批零 Rust、零 Kotlin、零 Gradle、零像素。

## 12.127 Bevy 地球页 typed geo observation owner（1条待统一批次销账；b304 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0742` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-ports + infiltrator-application + infiltrator-composition | `REL-0703`  [release: 0.70] [surface: core] [class: feature] |

**`b304` 裁决经纬度观测的 Core owner，Bevy 只消费（3 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`GlobeDataUpdated` 全仓只有测试触发，生产路径无 producer，
> `LastGlobeData` 默认 `None` → `unwrap_or_default()` → `has_plottable()==false`，
> 桌面与 Android 的 Bevy 地球页永久空态；`infiltrator-contract` 只有 `geo_region` 旗词表，
> 没有经纬度观测的 typed owner。
> ② **裁决**：publisher 是 application 层唯一 owner `GeoObservationApplication`，经
> `GeoObservationPort`（ports）读，composition 根 `build_geo_observation_application()`
> 提供生产 producer。不采用 Mihomo 连接元数据（无 typed 坐标来源）、不从 `geo_region`
> 猜坐标、不在 Bevy 塞本地节点列表。
> ③ **收口**：contract `GeoObservationSnapshot`（`CoreScope` + 单调 `revision` + plottable
> 节点）为唯一坐标真源；`GeoObservationReadback` 为 typed enum
> （`Observed`/`Unobserved`/`Unsupported`），`observe` 穷尽匹配；port 拒绝经 application
> 归一为 typed `Unsupported`；Bevy `GlobeObservation` 默认 `Unobserved`，
> `publish_globe_observation` 在 `Observed`+plottable 且与上次投影不同时发布 `GlobeDataUpdated`，
> 坐标仅来自契约投影（`lat_deg`/`lon_deg` → `GeoPoint`）。
> ④ **证据（L）**：contract+ports+application+composition+bevy-ui
> `cargo check --all-targets` RC=0；`cargo nextest run -p infiltrator-contract -p
> infiltrator-ports -p infiltrator-application -p infiltrator-bevy-ui` **1579/1579**
> （另 `bevy-ui --features capture-tools -E 'test(globe)'` **16/16**）；
> 五包 clippy `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `rg` 证明 Bevy 无本地坐标真源、`LastGlobeData` 空态旁路被替换为 typed 读回。
> ⑤ **诚实边界**：**生产 producer 未真实落地**——本机无 GeoIP 库/数据、无 endpoint 上报、
> 无 operator 配置点，composition 装配 `UnsupportedGeoObservationPort`，Bevy 渲染
> typed `Unsupported`，未伪造任何坐标；宿主侧把读回注入 Bevy `GlobeObservation` 的接线
> （desktop host）不在本批写权限内，Bevy 消费与发布机制已完整并经测试验证。

## 12.128 五段解析器与 dns_hosts 迁 mihomo adapter（1条待统一批次销账；b305 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704b` | `Integrated` / P1 | 7 | infiltrator-domain + mihomo-config + singbox-config | `REL-0704b0`（见过去佛 §12.112）  [release: 0.70] [surface: core] [class: feature] |

**`b305` 把 tun/dns/fake_ip/sniffer/proxy_providers/dns_hosts 的 YAML 解析迁到 adapter（7 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：domain 的 `dns`/`fake_ip`/`tun`/`sniffer`/`proxy_providers`/`dns_hosts`
> 六个文件直接持有 `serde_yaml_ng` 的 `Value`/`Mapping` 解析与写回，违反「domain 只留纯值、
> 纯校验、纯算法」的架构边界；YAML 段解析本属 Mihomo adapter 的专属职责。
> ② **收口**：全部 YAML 解析/写回函数迁入 `mihomo-config::profile_section_parser`（含
> `profile_section_parser_tests`），`profile_configuration_codec` 与 `infiltrator-test-support`
> 的 fake 同批改调新模块；domain 六个文件删除所有 YAML 函数与依赖，只留纯校验/纯算法
> （`validate_dns_config`/`validate_fake_ip_config`/`validate_tun_config`/`validate_sniffer_config`/
> `ProxyProvidersPayload`/`hosts_map_from_entries` 等）。三份 `SnifferConfiguration` 收口：
> contract `profile_configuration.rs` 是唯一 `pub struct` 定义，domain 仅 `pub use` 别名，
> adapter 直接使用 contract 类型。
> ③ **证据（L）**：domain+mihomo-config+singbox-config+test-support
> `cargo check --all-targets` RC=0；`cargo nextest run -p infiltrator-domain -p mihomo-config -p
> singbox-config -p infiltrator-test-support` **891/891**；四包 clippy
> `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `rg serde_yaml` 在 domain 六个文件零命中。
> ④ **诚实边界**：唯一新增依赖是 `infiltrator-test-support` 对 `mihomo-config` 的路径依赖
> （fake codec 调用 adapter 解析器的必要接线）；未跑 `cargo nextest --workspace` 与全量结构门，
> 留统一验证批次；零 UI、零像素、零 Gradle。

## 12.129 显式 YamlLayoutPolicy 与 provider 磁盘布局迁移（1条待统一批次销账；b306 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704c1` | `Integrated` / P1 | 2 | infiltrator-domain + mihomo-config + infiltrator-desktop | `REL-0704b`  [release: 0.70] [surface: host] [class: feature] |

**`b306` 收口 formatter 布局策略与 provider 磁盘布局（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：中性 formatter 把 Clash 顶键顺序写死为隐式默认；
> `rules::provider_store` 同时持有纯 payload 解构与桌面磁盘布局，使 domain 承担了
> `rules/<md5(url)>` 路径事实。
> ② **收口**：`YamlLayoutPolicy` 显式注入（无 bool 布局开关、无 domain 隐式 Clash fallback）；
> `CLASH_TOP_LEVEL_ORDER` 归 `mihomo-config::yaml_layout`；provider 磁盘布局整体迁入
> `infiltrator-desktop::rule_provider_layout`，domain 只留纯解构与共享 payload 上限。
> ③ **证据（L）**：domain+mihomo-config+desktop `cargo check --all-targets` RC=0；
> `cargo nextest run -p infiltrator-domain -p mihomo-config -p infiltrator-desktop` **1119/1119**；
> 三包 clippy `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `rg` 证明 `CLASH_TOP_LEVEL_ORDER`/provider cache 路径在 domain 清零。
> ④ **诚实边界**：`infiltrator-iced/src/update/ui.rs` 与
> `infiltrator-bevy-ui/src/pages/profiles_editor_state.rs` 的 `format_yaml(&text)` 旧调用
> 按 D3 归属 `REL-0704c3`，本条未越界改 UI；未跑 `--workspace` nextest 与全量结构门。

## 12.130 Bevy/Slint 消费统一备份投影（1条待统一批次销账；b307 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0708e` | `Integrated` / P1 | 2 | infiltrator-presentation + infiltrator-bevy-ui + infiltrator-slint | `REL-0708c`  [release: 0.70] [surface: slint] [class: feature] |

**`b307` 让 Bevy/Slint 消费统一备份投影与 typed intent（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`project_backup_restore` 没有生产消费者，Bevy/Slint 实际没有
> 加密备份入口；两表面若各自实现会造出第二份归档格式与命名规则。
> ② **收口**：Bevy 同步页卡片与 Slint 同步页工作台共同消费 `project_backup_restore`
> （status badge、receipt headline/detail、target/scope、可用归档数）；Bevy 新增
> `UiCommand::ExportBackup/RestoreBackup` 映射到 `CommandIntent`，Slint 新增
> `SYNC_EXPORT_BACKUP/SYNC_RESTORE_BACKUP`；目的地由 presentation 的
> `canonical_export_destination`/`canonical_restore_source` 单一命名源生成，UI 不自建
> 归档格式、不写临时路径、不硬编码 `.encpkg`。共享 owner 缺席时返回 `Failure::unsupported`；
> WebDAV 投递只渲染 owner 的 typed `Failed { DeliveryFailed }`，不伪造成功。
> ③ **证据（L）**：presentation+bevy-ui+slint `cargo check --all-targets` RC=0；
> `cargo nextest` **1041/1041**，`bevy-ui --features capture-tools` **854/854**；
> 三包 clippy `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `rg` 证明两表面生产源码内 `BackupBundle`/`ProfileBackupItem`/加解密函数零命中、
> 临时路径零命中、`.encpkg` 硬编码零命中。
> ④ **诚实边界**：**像素回执未采**——标准/紧凑真实回执归 `REL-0710/0711`，未采即未验收；
> Slint 口令保留在页面 draft（与 Iced 一致），Bevy 提交后清空。

## 12.131 D4 aggregation renderer 收口（1条待统一批次销账；b308 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704c2` | `Integrated` / P1 | 2 | infiltrator-domain + infiltrator-contract + infiltrator-ports + infiltrator-application + mihomo-config | `REL-0704c1`  [release: 0.70] [surface: core] [class: feature] |

**`b308` 把 aggregation renderer 从 domain 收回 adapter（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`domain::profile_aggregator` 同时持有清理/聚类算法与 Mihomo YAML
> renderer，`AggregationPlan` 直接携带 `yaml: String`；contract 的
> `AggregationCustomGroup`/`GeneratedGroupSnapshot` 用裸 `group_type: String`，
> `AggregationReport.yaml` 是裸 `String`。
> ② **收口**：domain 只产结构化 plan（counters/regions/groups/proxies），删除 `render_yaml`
> 与 `MultiSubscriptionAggregator`/`aggregate_profiles` legacy 入口；新增
> `AggregationRendererPort`，`MihomoAggregationRenderer` 在 `mihomo-config` 持有
> health-check、proxy-groups 与 final `MATCH` rule，`ProfileAggregationApplication` 缺
> renderer 时 fail-closed `Unsupported`；`group_type` 改 typed `AggregationGroupKind`，
> `yaml` 改 typed `AggregationDocument`（带 `AggregationDocumentFormat`）。
> ③ **下游集成**：contract 类型变更后，逐批迁移 `infiltrator-iced`（`group_type`、
> `format_yaml(content, policy)`、测试 fixture）、`infiltrator-slint` demo fixture 与
> `infiltrator-bevy-ui` 测试 fixture 到 typed 契约，工作区恢复可编译。
> ④ **证据（L）**：domain+contract+ports+application+mihomo-config `cargo check --all-targets`
> RC=0；`cargo nextest` **2193/2193**；五包 clippy `--all-targets -D warnings` RC=0；
> 包级 fmt RC=0；renderer golden 字节与旧输出逐字节一致
> （SHA-256 `264e4531c681a0770636f114c6be7a4ac2306ea912ce9f9dca8d260af2566085`）；
> scalars `pub yaml: String`/`pub group_type: String` 清零；下游 iced/slint/bevy 定向编译通过。
> ⑤ **诚实边界**：`mixin.rs` 的既有 YAML merge API 未整体下沉（其 `infiltrator-core`/
> `test-support`/UI 消费者超出本切片），本批只完成 aggregation renderer 与 converter
> aggregation 入口的 D4 收口；未跑 `--workspace` nextest 与全量结构门。

## 12.132 UI formatter 边界接线与 typed format seam（1条待统一批次销账；b309 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0704c3` | `Integrated` / P1 | 1 | infiltrator-presentation + infiltrator-ports + infiltrator-application + infiltrator-iced + infiltrator-bevy-ui + infiltrator-bevy-desktop-host + mihomo-config | `REL-0704c1`、`REL-0704c2`  [release: 0.70] [surface: bevy] [class: feature] |

**`b309` 把 Iced/Bevy 的 formatter 直调收回 typed application/port seam（1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：两个 UI 都直接持有中性 formatter 的布局策略；application 没有
> typed 入口做文档身份/engine scope 校验；Bevy 生产链走 `DesktopCommandSink`，只补
> `UiCommandSink` 默认方法会落到 typed `Unsupported`。
> ② **收口**：ports 新增 typed `ProfileDocumentFormatRequest`
> （`PreserveTopLevelOrder` / `EngineCanonical`）与窄端口
> `ProfileConfigurationCodecPort::format_document`；application 按 profile document
> identity 选 codec、校验 scope 后转 adapter；Mihomo adapter 的 `EngineCanonical` 分支
> 调用 `clash_layout_policy()`，`PreserveTopLevelOrder` 分支保留；UI 只发 typed 请求：
> Bevy 经 `CommandSinkHandle::format_profile_buffer` → `DesktopCommandSink` →
> `CoreApplication`，Iced 经 `CoreCommandIngress::format_profile_buffer` → 同一 seam。
> Iced/Bevy 生产源码的 `format_yaml`/`YamlLayoutPolicy` 直调同批清零。
> ③ **证据（L）**：七包 `cargo check --all-targets` RC=0；`cargo nextest` **2162/2162**；
> 七包 clippy `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `rg 'format_yaml|YamlLayoutPolicy'` 在 iced/bevy/bevy-desktop-host 生产源码 0 命中；
> `core-boundary-guard --mode enforce` violations=0。
> ④ **诚实边界**：本切片无页面布局/视觉/像素回执；两个 UI 当前发 `EngineCanonical`
> （Mihomo 文档按 canonical 顶键顺序重排），`PreserveTopLevelOrder` 仍由同一 typed 请求支持；
> sing-box codec 未实现 `format_document`，走 typed `Unsupported`（sing-box 无 YAML 布局策略）。

## 12.133 Bevy DNS history 消费与 Requests typed facet／三态（1条待统一批次销账；b310 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0714` | `Integrated` / P1 | 2 | infiltrator-bevy-ui + infiltrator-presentation + infiltrator-contract | `REL-0713`  [release: 0.70] [surface: bevy] [class: feature] |

**`b310` 让 DNS history 投影有真实消费者，并补齐 Requests 三类 facet 与第三态（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`project_dns_history_page` 在 presentation 存在但三个表面都没有真实
> 消费者（Bevy 只在 demo 用 `Default`）；contract 的 Requests 只有 keyword/network/outbound/status
> 四维，缺上游 5 facet 里的 `rule`/`MITM`/`app`；`RequestFeed` 只有 `Recent|Live` 两态，
> 「关闭实时」没有 typed 表达。
> ② **收口**：contract 新增 `RequestRuleKind`（未知规则显式 `Other(String)`）、
> `RequestAppId`（校验后的 typed newtype）、`RequestMitmObservation`
> （产品边界默认 `Unsupported`，只有引擎真实 `Intercepted` 才产生 facet）；
> `RequestFeed` 改 `Recent|Live|Closed` 三态 + `RequestFeedEvent` typed transition；
> Bevy `dns_projection` 从 `snapshot.dns_query_history` 调 `project_dns_history_page`，
> `DnsLineKind::HistorySummary/HistoryRows` 在 `DnsProjectionUpdated` 时原地 restamp。
> 行预算：`request_tracker.rs` 拆出 `facets.rs`（248 行），根文件 646 行、`dns.rs` 777 行，均 <800。
> ③ **证据（L）**：contract+presentation+bevy-ui `cargo check --all-targets` RC=0；
> `cargo nextest` **1293/1293**（另 `bevy-ui --features capture-tools` 定向 **1/1**）；
> 三包 clippy `--all-targets -D warnings` RC=0；`cargo fmt --all --check` RC=0；
> `typed-state-guard --mode enforce` 本切片 findings=0；`rg` 证明 `project_dns_history_page`
> 在 `surface_projection.rs` 生产路径被调用、`RequestFeed` 为三态、facet 一次发布。
> ④ **诚实边界**：未采标准/紧凑真实像素回执（归 `REL-0710/0711`）；「关闭实时」的按钮/菜单
> 交互路径留给 `REL-0715`；本仓不做 MITM，`Unsupported` 是产品边界事实。

## 12.134 Bevy 资源清单 typed owner 与 8-vs-11 差量裁决（1条待统一批次销账；b312 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0713` | `Integrated` / P1 | 2 | infiltrator-presentation + infiltrator-bevy-ui | `REL-0704`、`REL-0703`  [release: 0.70] [surface: bevy] [class: feature] |

**`b312` 把 Bevy 外部资源清单收归 presentation 唯一 typed 投影（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：Bevy 没有独立 `Resources` 路由，外部资源实际折叠在 Rules 的 Providers
> 分区；Providers 行在 Bevy 侧持有一份本地 `RuleProviderItem`，summary、单行刷新与「全部刷新」
> 各自读字段；上游 Resources 的 Geo 逐资产清单、远程 icon sets、remote scripts、MITM modules
> 在本仓没有 owner。
> ② **收口**：presentation 新增唯一 typed `ResourceManifestProjection`
> （`rule_providers` + `ResourceBulkRefreshScope::RuleProviders` +
> `ResourceFamilyUnavailable::{GeoDatabaseInventory,RemoteIconSets,RemoteScripts,MitmModules}`），
> 由 Bevy 生产路径 `surface_projection.rs` 构造；Providers 行、summary、单行刷新与批量刷新
> 全部消费该 manifest；本地 `RuleProviderItem` 副本删除。未暴露的资源家族显式登记为
> `ResourceFamilyUnavailable`，不伪造空列表。
> ③ **8 vs 11 差量裁决**：Bevy UI 包入口的
> 「8 变体 vs 上游 11 widget 差量裁决」逐项映射 11 个上游 widget，结论是 11→8 为事实组合、
> 平台边界与 destination 归属后的身份收敛，不新增 3 个 `OverviewCardKind`，不重开 `FLCLASH-002`。
> ④ **证据（L）**：`cargo check -p infiltrator-presentation -p infiltrator-bevy-ui --all-targets`
> RC=0；`cargo nextest run -p infiltrator-presentation -p infiltrator-bevy-ui` **643/643**；
> 两包 clippy `--all-targets -D warnings` RC=0；两包 `cargo fmt --check` RC=0；
> `typed-state-guard --mode enforce` findings=0；`rg 'RuleProviderItem|projection.providers'`
> 在 Bevy 源码与测试 zero-hits；`manifest.rule_providers`/`bulk_refresh` 生产路径真实命中。
> ⑤ **诚实边界**：未改页面布局/视觉，未采标准/紧凑像素回执（归 `REL-0711`）；
> 没有新增独立 Resources 页面，只裁决并接通产品已有的 Rules Providers 资源清单。

## 12.135 Iced Core 读回接线与可选集成 typed Unsupported（1条待统一批次销账；b313 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0716` | `Integrated` / P1 | 2 | infiltrator-iced + infiltrator-contract + infiltrator-application | `REL-0706c`、`REL-0708d`  [release: 0.70] [surface: iced] [class: feature] |

**`b313` 把 Iced 的 17 项对标缺口拆成「已具备 Core / 仍缺 Core / 纯 UI」并接完 Core 读回（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：Iced 的 `FLPARITY-056`/`FLPARITY-057` 17 项里，一部分已有共享
> Core owner 但 Iced 没有消费面（启动策略、控制器读回、本地备份、MCP/Sub-Store 裁决），
> 另一部分根本没有 Core owner（订阅导入代理策略、Profile 排序持久化、侧栏排序/锁定、
> 控制器写策略）。在 UI 就地补会造出第二业务真源。
> ② **收口**：`StartupPolicySurface` 以 typed `StartupPolicyPhase` +
> `StartupPolicyWritePhase` 消费 `SettingsApplication` 的持久化读回与 typed intent，
> 设置系统的集成卡同时展示 `OptionalIntegration::{SubStore,Mcp}` 的 0.70
> `Unsupported` 裁决；控制器卡改读 `REL-0706c` 的同一 controller policy 读回；备份只经
> `canonical_export_destination`/`canonical_restore_source` 发 typed command，Iced 不再构造
> `BackupBundle` 或临时目录。`CommandHandler::settings_application()` 与
> `CoreApplication::settings_application()` 提供唯一 settings owner 借用，不打开第二份 store。
> ③ **逐项裁决**：规则行编辑/删除/按位插入、订阅卡单项刷新、二维码导出为纯 UI；
> 剪贴板粘贴、编辑订阅信息、下钻明细表、会话数统计、本地备份已完成；静默启动/无核心退出、
> 控制器读回、MCP/Sub-Store 已接 Core；导入走代理、拖拽排序、侧栏排序/锁定、控制器写策略
> 仍缺 Core；b313 的两路审计最终只保留 `REL-0746`（导入代理）、`REL-0748`（Overview 锁定）、
> `REL-0749`（控制器写）三条，`REL-0747`（Profile 排序 owner）经复查后撤销（owner 已存在）。
> ④ **证据（L）**：`cargo check -p infiltrator-contract -p infiltrator-application -p infiltrator-iced
> --all-targets` RC=0；`cargo nextest run -p infiltrator-contract -p infiltrator-application
> -p infiltrator-iced` **1950/1950**；三包 clippy `--all-targets -D warnings` RC=0；
> `cargo fmt --all --check` RC=0；`iced-dead-input-guard` findings=0；
> `iced-observation-routes` 0 findings；`typed-state-guard` findings=0；
> `implicit-state-audit` candidates=24 undecided=0 open=0；`line-guard` violations=0；
> `rg 'BackupBundle|ProfileBackupItem|encrypt_|decrypt_|temp_dir'` 在 Iced 备份生产源码 0 命中。
> ⑤ **诚实边界**：未采标准/紧凑真实像素（归 `REL-0712`）；控制器仅读回，端口/密钥编辑没有
> typed Core 写命令；规则行编辑、订阅刷新、流量历史清空、二维码导出仍待纯 UI 切片；
> 四项新 Core 缺口只立条目，不在本批施工。

## 12.136 Bevy Requests 关闭实时与五类 facet 交互（1条待统一批次销账；b314 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0715` | `Integrated` / P1 | 2 | infiltrator-bevy-ui | `REL-0714` [release: 0.70] [surface: bevy] [class: feature] |

**`b314` 让 Bevy Requests 的实时开关与 facet 过滤成为真实交互（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：b268 只交付了 Requests 路由与导航行；b310 交付了 typed facet/三态，
> 但页面仍是静态场景——feed tabs 不可点、没有「关闭实时」、五类 facet 只存在于 contract。
> ② **收口**：新增 `RequestsViewState { feed, facets }`，feed 只经 `RequestFeed::apply` 迁移；
> tabs 可点击，Live→Closed→Recent→Live 路径成立；「关闭实时」只在 Live 可见，关闭后显示
> Recent 记录；五类 facet 行（network/rule/MITM/app/outbound）全部由
> `RequestTrackerSnapshot::facet_options()` 生成，过滤统一走 `RequestFeed::filter_with_facets`；
> 交互时重投影行可见性、摘要与 chip 选中态，不重建子树；Bevy 侧无字符串匹配或第二 record 列表。
> ③ **证据（L）**：`rustfmt --check`、`line-guard`、`bevy_bsn_guard`、`bevy_rem_guard`、
> `typed-state-guard`、`implicit-state-audit` 均通过；headless 测试覆盖 feed 切换、
> Live→Closed→Recent、关闭控件仅在 Live、五类 facet 选项来自 snapshot、五类过滤后行集变化。
> ④ **诚实边界**：未采像素（归 `REL-0711`）；页面只在挂载时生成行，`SurfaceSnapshotUpdated`
> 不会增删记录，Live 会停在旧帧——该增量刷新已单列 `REL-0751`（1 pt），不冒充已交付。

## 12.137 标题栏平台分支与三表面同源（1条待统一批次销账；b314 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0718` | `Integrated` / P2 | 2 | infiltrator-contract + infiltrator-desktop + infiltrator-iced + infiltrator-bevy-ui + infiltrator-slint + scripts/parity | 无  [release: 0.70] [surface: mixed] [class: feature] |

**`b314` 把桌面标题栏条带从跨平台 38 收成按平台 typed 决议（2 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：pinned FlClash 给 Windows/Linux 32dp、macOS 28dp，而本仓
> `CHROME_DRAG_STRIP_HEIGHT_PX = 38` 是 b102 定的单一常量，从未按上游任一分支裁决；
> 三表面各自消费这个跨平台数，判定器也把它当唯一页身原点。
> ② **收口**：contract 发布 `CHROME_DRAG_STRIP_HEIGHT_WINDOWS_LINUX_PX = 32`、
> `CHROME_DRAG_STRIP_HEIGHT_MACOS_PX = 28`、`DesktopPlatformKind::host()`、
> `chrome_drag_strip_height_px()`、`WindowChrome::frameless(platform)`；
> `WindowChrome::FRAMELESS` 按宿主平台解析，`TitleBarInsets::for_platform` 读同一函数。
> Desktop `WindowChromePlan.platform`/`title_bar_height`/`contract_chrome()` 同源；
> Iced/Bevy/Slint 三表面只读契约值，不再写 38/32/28 字面量；X11/Other 保持
> `SystemDecorated` 且高度 0。Python `window_header_band_px()` 解析契约 resolver 的
> Linux 分支（capture 宿主），fixture 顶距/栈底/折叠钮带随条带漂移，并新增
> 「契约改 40 → fixture 必须整体漂移」自测。
> ③ **证据（L）**：`cargo nextest run -p infiltrator-contract -p infiltrator-desktop
> -p infiltrator-iced -p infiltrator-slint` **1961/1961**；`space_utilization.py --self-test`
> **80/80**；`cargo check --workspace --all-targets` RC=0；`cargo fmt --all --check` RC=0；
> `typed-state-guard` 0、`line-guard` 0、`slint-viewport-tier-guard` 0、`bevy_rem_guard` 0。
> ④ **诚实边界**：未采任何像素，`REL-0710/0711/0712` 必须按新条带整批重采；
> `CHROME_DRAG_STRIP_HEIGHT_PX` 仅保留为 Windows/Linux 32 的兼容别名，新代码不得再以它
> 作为跨平台真源；Windows/macOS 宿主构建与实机仍未跑。

## 12.138 0.70 Core-UI 与 Bevy Requests 增量刷新（3条待统一批次销账；b317 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0751` | `Integrated` / P1 | 1 | infiltrator-bevy-ui | `REL-0715`  [release: 0.70] [surface: bevy] [class: feature] |
| `REL-0748` | `Integrated` / P1 | 2 | infiltrator-contract + infiltrator-application + infiltrator-iced | `REL-0716`  [release: 0.70] [surface: mixed] [class: feature] |
| `REL-0746` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-ports + infiltrator-http + infiltrator-core + infiltrator-application + infiltrator-iced | `REL-0716`  [release: 0.70] [surface: mixed] [class: feature] |

**`b317` 把 Requests 增量刷新、Overview 布局锁与订阅导入网络策略一次收口（6 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`REL-0715` 的 Requests 页只在挂载时生成行，后续
> `SurfaceSnapshotUpdated` 不会增删记录，Live 流停在旧帧；`OverviewLayoutSnapshot` 只有
> order/customized，没有互斥的布局锁事实；订阅 URL 导入没有 typed 网络策略，Iced 只能
> 直连，无法显式走运行内核代理，也没有 fail-closed 的策略校验。
> ② **收口**：Requests 新增 `RequestsProjectionUpdated`，由共享 snapshot fanout 触发；
> 行按 `RequestRecordRow` 身份增删、保留全部 owner records、按当前 projection 切换可见性，
> 六个动态文本与状态 ink 原地 restamp，摘要同步；不再按过滤结果重建行，也不整页重挂。
> Overview 在 `OverviewLayoutSnapshot` 增加 serde-default `locked`，owner 新增
> `set_locked`，锁定后 move/reorder/reset 都是 typed no-op；新增
> `CommandIntent::SetOverviewLayoutLock` 与输出校验，Iced 消费同一 snapshot，锁定后隐藏
> 上下移/重置并只显示解锁入口。订阅导入新增
> `ProfileImportNetworkPolicy::{Direct,RuntimeProxy}`，application 在网络访问前校验
> loopback HTTP/端口/无凭据/无路径；`SubscriptionSource::fetch_with_network_policy` 对
> 未实现代理的 adapter 返回 typed `Unsupported`，绝不回落直连；`infiltrator-http` 提供
> 显式代理 client，Iced 从运行内核读取 endpoint 后发 typed policy，无运行内核或端口
> 未配置时明确失败。`CommandIntent::ImportSubscription` 同批携带 policy，Bevy/Slint
> 的现有导入入口显式传 `Direct`，没有隐式默认。
> ③ **证据（L）**：`cargo check -p infiltrator-contract -p infiltrator-ports -p infiltrator-http
> -p infiltrator-core -p infiltrator-application -p infiltrator-iced -p infiltrator-bevy-ui
> -p infiltrator-slint -p infiltrator-android -p infiltrator-admin -p infiltrator-cli
> --all-targets` RC=0；Requests+规则投影 headless **7/7**；Overview contract **4/4**、
> application **22/22**、Iced responsive **12/12**；订阅策略 contract **2/2**、
> 真实本机 HTTP 代理转发 **1/1**、application 导入 **5/5**；`cargo fmt --all` RC=0。
> ④ **诚实边界**：未采标准/紧凑真实像素（归 `REL-0711`/`REL-0712`）；CLI/Android/Admin
> 当前显式传 `Direct`，尚未各自提供“走内核代理”的 UI/参数开关；Overview 锁仍是
> application 内存 owner 的 revision 读回，不新增跨进程持久化格式；统一 workspace
> nextest/clippy 与结构门留收尾批次。

## 12.139 Slint 共享键盘焦点载体裁决（1条待统一批次销账；b318 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0750` | `Integrated` / P1 | 1 | infiltrator-slint + infiltrator-contract + scripts/parity | `REL-0710`  [release: 0.70] [surface: slint] [class: feature] |

**`b318` 把无独立页面载体的 `shell-keyboard-focus/slint` 从虚报 `implemented` 降为 `pending`（1 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：Slint 测试明确断言 `shell-keyboard-focus` 不得作为独立页面业务激活，
> capture 矩阵也主动跳过它，但 `cross_surface_manifest.tsv` 仍记 `implemented`，使 Slint
> 的 58 格 `implemented` 虚高；键盘焦点、IME 与窗口节拍实际由外壳和 Slint 工具包承载。
> ② **收口**：`FeatureSpec::slint_page` 置空，manifest 与 scenario 证据降为 `pending`，
> 生成器把共享外壳业务排除在业务 capture 矩阵之外；Slint 文档同步为 **59 个已承载格 +
> 1 个 pending**。没有补假页面、假矩阵行或假像素。
> ③ **证据（L）**：契约注册表定向 **1/1**；Slint capture-scenario **2/2**；矩阵生成器
> **10/10**；`parity coverage guard --self-test` PASS、`--mode enforce` OK；
> `resolve_surface_evidence.py --structure-only` `status=pass`；
> `parity reference guard --self-test` **5/5**、enforce `180 cells / 102 ready / 0 findings`；
> `doc-governance-guard` OK；`rustfmt --check`、Python 编译、`git diff --check` 通过。
> ④ **诚实边界**：Slint 仍只有 **2 ready + 57 implemented + 1 pending**；像素重采仍归
> `REL-0710`，本批不把 `pending` 算作认证；`line-guard` 另报 `bus.rs` 行预算问题，
> 由父工流在统一批次修正。

## 12.140 Iced 连接流暂停与进程图标（1条待统一批次销账；b319 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `FLPARITY-055` | `Integrated` / P2 | 8 | infiltrator-iced + infiltrator-contract + infiltrator-domain + infiltrator-presentation | `CPPARITY-006-UI`  [release: 0.70] [surface: mixed] [class: feature] |

**`b319` 把连接页最后两项交互补齐，并把消息总线按聚合器业务族拆出（8 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：`FLPARITY-055` 的流式暂停与应用图标仍缺；同时 `types/message/bus.rs`
> 在聚合器、Controller 与 Requests 变体迁入后越过 800 行预算。连接页的暂停若在 UI 用
> `bool` 或直接丢弃消息，会形成隐式状态与第二事实源；进程图标若在视图里重新解析路径，
> 会与 `ProcessIconToken` 的分类规则分叉。
> ② **收口**：`ConnectionFeedState` 以 `Live` / `Paused { pending }` 表达互斥阶段；
> 暂停时只保留最新 owner frame，恢复时才应用，Core 观察流不被停止；连接页显示
> `connections_stream_paused` 并给出 typed `ToggleConnectionsFeed`。共享投影在
> `ConnectionTableRow` 上发布唯一 `ProcessIconToken`，Iced 只把类别映射为现有 Lucide
> 图标，不再解析进程路径。`Message::Aggregator(AggregatorAction)` 把 29 个聚合器
> 松散变体收成一个 typed 意图族，`bus.rs` 行预算恢复为 0 违规；消息调试输出与
> Controller action 同步。
> ③ **证据（L）**：`cargo check -p infiltrator-iced -p infiltrator-presentation
> -p infiltrator-shared -p infiltrator-bevy-ui -p infiltrator-slint --all-targets` RC=0；
> 五包 `clippy --all-targets -- -D warnings` RC=0；五包 nextest **1767/1767**
> （presentation 连接表 **16/16**、Iced 聚合器 wave2 **7/7**、暂停帧定向 **1/1**）；
> `i18n-guard` **0**、`shared-copy-guard` **0**、`line-guard` **0**（3089 files）、
> `typed-state-guard` **0**、`implicit-state-audit` **24/0/0**、`iced-dead-input` **0**、
> `doc-governance` OK；`cargo fmt --all` RC=0。
> ④ **诚实边界**：未采标准/紧凑真实像素（归 `REL-0712`）；暂停是表面观察冻结，
> 不是停止 Core 的采集；应用图标是类别级 canonical Lucide 图标，不是平台原生
> 可执行文件图标；统一 workspace nextest/clippy 与结构门留收尾批次。

## 12.141 0.70 依赖配套最新与全量 freshness 收口（4条待统一批次销账；b320 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0761` | `Integrated` / P0 | 2 | `scripts/quality/dependency-freshness-guard.py` + `dependency_freshness_ledger.json` + `scripts/quality/tests/test_dependency_freshness_guard.py` | `REL-0744`  [release: 0.70] [surface: infra] [class: feature] |
| `REL-0762` | `Integrated` / P2 | 1 | `crates/infiltrator-slint/lumen-source/tools/{flag-renderer,ui-preview}` + `SOURCE_IMPORT_MANIFEST.json` | `REL-0761`  [release: 0.70] [surface: slint] [class: feature] |
| `REL-0763` | `Integrated` / P0 | 3 | `Cargo.toml` + `Cargo.lock` + `android/toolchain.properties` + `android/gradle/libs.versions.toml` + Android Gradle manifests + `infiltrator-profile-store` | `REL-0761`  [release: 0.70] [surface: android] [class: feature] |
| `REL-0764` | `Integrated` / P1 | 1 | L2 上游依赖升级文档 + freshness ledger allowlists | `REL-0761`、`REL-0763`  [release: 0.70] [surface: infra] [class: feature] |

**`b320` 把“全部依赖配套最新”从主 manifest 扩展到真实发布来源，并完成可独立升级族（7 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **真正找到的问题**：旧 freshness 台账只读 `[workspace.dependencies]`，漏掉 workspace
> 成员直接声明、两份独立 Lumen 工具锁、AndroidX 版本目录与 ktlint/Detekt 插件；
> `resvg = 0.48.1` 与工具内 `slint = 1.18` 已落后，`ui-preview` 的 path 还指向不存在的
> `lumen-source/Cargo.toml`，即使不升级也无法独立构建；AndroidX Compose 1.13 的 AAR
> metadata 要求 `compileSdk 37.1`，项目仍编译 `37.0`。
> ② **收口**：freshness guard 现覆盖五个来源，workspace 成员多余的 26 个直接包、两份
> Lumen 工具锁、11 个 AndroidX/Maven catalog pin、ktlint 14.2.0 与 Detekt 1.23.8 全部入账，
> 并拒绝 Gradle 依赖字符串私带版本；`age` 升 0.13.0（启用 `legacy-decrypt`，测试密钥改为
> 确定性 secret 构造），`resvg` 升 0.50.0、工具 Slint 升 1.19.1，工具 path/workspace 边界与
> 当前 `AppWindow` typed 接口同批修复；Android 工具链升 `compileSdkMinor=1` / platform 37.1，
> 所有硬编码 AndroidX/JNA/JUnit/Test 版本收归 `android/gradle/libs.versions.toml`。
> ③ **证据（L）**：`dependency-freshness-guard --mode enforce` **5 sources / 134 entries /
> 5 allowlist / 0 findings**，self-test **14/14**、unittest **4/4**；`android-toolchain.py check`、
> `:app:checkComposeDebugAarMetadata`、`:app:checkComposeDebugAndroidTestAarMetadata`、
> `:core-host-tests:test` 全绿；`flag-renderer` 与 `ui-preview` `cargo check --locked` RC=0；
> `slint-source-import-guard` 718 files / 40 patched / 0 findings；profile-store age 定向
> **10/10** + clippy；五包 nextest **1767/1767** + clippy `-D warnings` RC=0；
> `license-guard` version-drift=0、`dependency-policy-guard` 0、`cargo deny check` 四项 ok。
> ④ **诚实边界**：`accesskit` 跟随 Bevy 0.20.1、`wgpu/naga` 跟随 Iced 0.14、ICU 跟随 Boa、
> `matchit` 跟随 axum；这些 paired pin 与 Gradle/AGP/KGP、Detekt 稳定线在 L2 上游依赖升级文档
> 与 ledger allowlist 中显式登记，不冒充绝对最新。AndroidX 只做 AAR metadata 与 JVM 测试，
> 三 flavor release/真机像素仍归 `REL-0719`；全仓 nextest/clippy 与结构门留统一批次。

## 12.142 0.70 配套最新工具链、控制器写策略、版本真源与结构门红腿收口（7条待统一批次销账；b321/b322 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0745` | `Integrated` / P2 | 1 | `android/build.gradle.kts` + `android/gradle/wrapper/gradle-wrapper.properties` + `android/toolchain.properties` + `scripts/android-toolchain.py` | KGP 2.5.0 稳定版与官方 AGP/Gradle 支持矩阵已到位  [release: 0.70] [surface: android] [class: feature] |
| `REL-0749` | `Integrated` / P1 | 3 | infiltrator-contract + infiltrator-ports + infiltrator-application + mihomo-config + singbox-api + infiltrator-desktop + infiltrator-iced | `REL-0706c`（读回已交付）  [release: 0.70] [surface: mixed] [class: feature] |
| `REL-0766` | `Integrated` / P1 | 2 | `scripts/quality/test-layout-guard.py` + `infiltrator-iced` | `REL-0749`、`REL-0717`  [release: 0.70] [surface: iced] [class: bug] [fix-by: 0.71] [arch: no] |
| `REL-0767` | `Integrated` / P1 | 1 | `scripts/quality/tests/test_i18n_guard.py` + Slint PO/catalog | `REL-0762`  [release: 0.70] [surface: slint] [class: bug] [fix-by: 0.71] [arch: no] |
| `REL-0769` | `Integrated` / P2 | 1 | `crates/infiltrator-bevy-widgets` + `scripts/quality/bevy_rem_inventory.json` | `BEVYCAP-001.2`  [release: 0.70] [surface: bevy] [class: bug] [fix-by: 0.71] [arch: no] |
| `REL-0752` | `Integrated` / P0 | 2 | `crates/infiltrator-slint/ui/components/product-identity.slint` + `crates/infiltrator-slint/src/lumen_projection.rs` + `scripts/quality/slint-syntax-guard.py` | 无  [release: 0.70] [surface: slint] [class: architecture] [arch-by: 0.73] |
| `REL-0753` | `Integrated` / P1 | 2 | `scripts/quality/product-version-guard.py` + `scripts/quality/check-structure.sh` | `REL-0752`  [release: 0.70] [surface: infra] [class: feature] |


**`b322` 产品版本真源与副本守卫（4 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：Slint `ProductIdentity.version` 默认值改为空占位，运行时唯一由
> `ProductVersion::SEMVER` 注入；`slint-syntax-guard --self-test` 与 enforce 全绿。
> 新增 `product-version-guard.py`，校验 workspace 版本、Slint live UI、Lumen projection、Cargo.lock
> workspace 包、迁移指南与三份 NSIS `DisplayVersion` 的一致性，并含 planted 负例；self-test 与 live
> enforce 均通过。版本身份不再在 Slint global 或守卫自测中复制 `0.68.7`。

**`b321` 配套最新 Android 工具链、控制器写策略收口与三条结构门红腿修复（8 pt / `Integrated`）**：
> **L 回执（2026-12-02）**：
> ① **`REL-0745` 外部阻塞已解除**：KGP 2.5.0 稳定版已发布（Maven Central metadata `lastUpdated=20261202085914`），
> AGP 9.5.3（最新稳定）与 Gradle 9.9.3（当前 stable）构成配套线；`android-toolchain.py check` 全绿
> （JDK 21 / Gradle 9.9.3 / AGP 9.5.3 / KGP 2.5.0 / platform 37.2 / Build Tools 37.0.0 / NDK 30 / cmdline 23），
> `:app:checkBevyDebugAarMetadata`、`:app:checkComposeDebugAarMetadata`、`:app:checkSlintDebugAarMetadata`、
> `:app:checkComposeDebugAndroidTestAarMetadata` 与 `:core-host-tests:test` 全部通过（Gradle `BUILD SUCCESSFUL`，
> 三 flavor AAR metadata 与 JVM harness 均绿）。**诚实边界**：三 flavor `assemble*Release` 与
> `:app:androidLintGate` 尚未在该 tuple 上重跑，归 `REL-0719` 的统一发布批次；Windows/macOS 宿主未跑。
> ② **`REL-0749` 控制器写策略已完整落地**：contract 已有 typed `ControllerPolicy` / `ControllerEndpointIntent` /
> `ControllerEndpointObservation` / `ControllerEndpointWriteReceipt` 与 revision 校验（`controller_policy.rs`）；
> ports 已有 `ControllerEndpointWriter`（`endpoint.rs`）；application `ControllerEndpointApplication` 持 revision
> 围栏并校验 loopback/凭据；Mihomo `ProfileEndpointSource` 与 sing-box `SingBoxControllerEndpointSource` 均实现
> 写回与 readback；Desktop 组合根与 surface reader 注入同一实例；Iced 已有 typed `ControllerPolicy` 消息、
> `ControllerEndpointEditor` 状态与 `view/settings/controller.rs` 编辑器。**UI 只发 typed 命令、不保存第二份
> 端点事实**；`controller_port` 读回来自 `REL-0706c` 同一 owner。本条迁入过去佛，控制器表面像素回执随
> `REL-0712` 的整批重采。
> ③ **三条结构门红腿已修**：`REL-0766` 把 `controller_policy`、`startup_policy`、`window_chrome` 三处内联测试
> 迁到 path-mounted `tests/gui/{controller_policy_tests,startup_policy_tests,window_chrome_tests}.rs`，
> `test-layout-guard --mode enforce` **violations=0**，`cargo nextest -p infiltrator-iced` **619/619 PASS**；
> `REL-0767` 把 `scripts/quality/tests/test_i18n_guard.py` 的期望 inventory 从硬编码 411 改为从 Slint UI tree
> 派生并加逐文件可达性断言，定向 **17/17**、`i18n-guard --mode enforce` **total=0**；
> `REL-0769` 的 `Val::Px(palette.control_radius_px)` 已在并行会话收口为 rem 通道，
> `bevy_rem_guard --mode enforce` **violations=0 drift_notices=0**，旧 `card.rs` 路径已不存在。
> ④ **同批修正 freshness 自测夹具**：把 Lumen 工具台账键改为与真实 `flag-renderer/<pkg>`、`ui-preview/<pkg>`
> 同形，补齐 `android.sdk.platform` 与两份 sibling build 文件，`--self-test` 恢复 **14/14**；
> `--mode enforce` **sources=5 entries=141 allowlist=7 findings=0**。
> ⑤ **诚实边界**：`REL-0768` SemVer baseline 仍开放——6 条 diff 全部来自 `FLPARITY-053/055` 的
> `1.0.0-rc.1` 未发布 API 扩展，正确裁决是**保留 rc 基线、待 API 切片提交后用真实 HEAD 重新 capture**，
> 不在脏工作树上伪造 baseline；`REL-0765` import-guard 的 190 条机械迁移仍待按 owner 分批。
> 全仓统一 nextest/clippy、三 flavor release 与结构门全腿留统一验证批次。

## 12.143 0.70 import hygiene 清零（1条待统一批次销账；b323 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0765` | `Integrated` / P0 | 3 | `scripts/quality/import-guard.py` + `infiltrator-contract` / `infiltrator-iced` / `infiltrator-presentation` / `infiltrator-test-support`（305 个 `Message` 导入迁到定义模块 `types::message::bus` 并删除再导出；38 处 inline path/re-export 清零） | `REL-0704a`、`REL-0704b/c`  [release: 0.70] [surface: infra] [class: architecture] [arch-by: 0.73] |

**`b323` 把 import hygiene 从 190 条降到 0（3 pt / `Integrated`）**：
> ① **真正的根因**：`types::message` 用 `pub use bus::Message` 提供再导出，305 个生产与测试文件从
> 该再导出导入；import 守卫明确禁止再导出，机械改几个点只会把违规挪位。收口是把 `bus` 声明为
> `Message` 的定义模块（公开），所有调用点改为 `types::message::bus::Message`，并删除 `pub use`。
> 同批把 38 条 inline long path（contract 5、Iced 33）逐条迁到定义模块导入。② **编译暴露的真实缺口**：
> Iced 新功能此前没有全目标编译——`TunConfig`/`TunConfigPatch` 仍走已删除的 domain 类型，
> 代理组四处 `on_input_maybe` 把枚举构造器当闭包、启动 `CoreConnected` 少了 mapper、
> `RuleListInteraction` 仍引用私有再导出；均按定义路径与 typed 回调修正，没有新增兼容层。
> ③ **证据（L）**：`import-guard --mode enforce` **3111 files / 0 violations**；
> `cargo nextest -p infiltrator-contract -p infiltrator-iced -p infiltrator-presentation -p infiltrator-test-support`
> run `4e709053-8d57-4f99-8246-a89c1bc710e9` **1833/1833 passed / 0 skipped**；
> 四包 clippy `--all-targets -D warnings` RC=0；`test-layout-guard` violations=0。
> ④ **诚实边界**：全仓 `--workspace` nextest/clippy 与结构门全腿仍留统一验证批次；
> `REL-0768` SemVer baseline 仍开放；本批零像素、零 wire、零 vendor/patch。

## 12.144 0.70 代理组编辑器与桌面启动装配（2条待统一批次销账；b323 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `FLPARITY-053` | `Integrated` / P1 | 9 | `lurker-core-contract::proxy_group` + `infiltrator-ports` + `infiltrator-application::proxy_group_application` + `mihomo-config` / `singbox-config` proxy-group codec + `infiltrator-iced` state/modal/intent | `FLPARITY-052`（同批语料）、`FLCLASH-001`  [release: 0.70] [surface: mixed] [class: feature] |
| `FLPARITY-057` | `Integrated` / P2 | 9 | `infiltrator-desktop::startup_host` + `infiltrator-iced::desktop_composition` / `update::host_startup`（typed startup plan、HideWindow、ConnectActiveProfile、ExitWithCore 与 host 退出领取） | `FLCLASH-001`（core 方法面 wire 对照）  [release: 0.70] [surface: mixed] [class: feature] |

**`b323` 把两条父条的窄尾收口（18 pt / `Integrated`）**：
> ① `FLPARITY-053` 的代理组编辑器已贯通 contract/port/application/两 adapter/Iced：typed
> `ProxyGroupEdit` 覆盖创建、改名、改策略、加/删/移成员与删除组；Iced 只消费 owner 的
> `ProxyGroupConfigurationSnapshot`，不在表面保存第二份组列表；`on_input_maybe` 的四处回调
> 改为 typed mapper，`select_group` 前置契约由测试钉住。② `FLPARITY-057` 的桌面 host 已真实消费
> `AppSettings.startup`：启动前读取 typed plan，`HideWindow` 不呈现首窗，`ConnectActiveProfile`
> 在 Core owner 装好后发出，`ExitWithCore` 在 Core 停止读回后有序退出；没有窗口或 Core 失败时
> 保留窗口与 typed failure。③ **证据（L）**：四包 nextest run
> `4e709053-8d57-4f99-8246-a89c1bc710e9` **1833/1833 passed**；四包 clippy `--all-targets -D warnings`
> RC=0；`import-guard` 0。④ **诚实边界**：`FLPARITY-053` 的 17 张 proxies 帧像素仍随 `REL-0712`
> 整批重采；`FLPARITY-057` 的真实桌面托盘/隐藏启动回执仍属 `REL-0712`/平台证据批次；本批不伪造 D 级证据。

## 12.145 0.70 打包与测试工具修订收口（1条待统一批次销账；b324 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0771` | `Integrated` / P1 | 2 | `android/toolchain.properties` + `scripts/android-toolchain.py` + `.github/workflows/android.yml` + `scripts/android-emulator-tests.sh` + `.github/workflows/release.yml` + `packaging/linux/appimage/appimage-toolchain.json` + freshness ledger | `REL-0763`、`REL-0765`  [release: 0.70] [surface: infra] [class: architecture] [arch-by: 0.73] |

**`b324` 把 Android 测试 SDK 与桌面打包工具从漂移的默认值收成可复验修订**：
> ① **Android 测试工具链**：Google stable channel 的 `platform-tools` **37.0.3**、
> emulator **37.3.10**、API 36 `default;x86_64` 系统镜像 **r2** 进入
> `android/toolchain.properties`。CI 与模拟器脚本用 SDK Manager 的正式包名从稳定通道安装，
> `android-toolchain.py` 在 Rust/NDK 就绪后核对已安装的 Platform-Tools。设备测试路径额外核对
> emulator 与镜像的 revision/API/tag/ABI。
> 本机以经验证的 Temurin `21.0.13.1+2`、platform 37.2、Build Tools 37.0.0、NDK 30、
> cmdline-tools 23.0 和上述三件修订运行 `check --emulator`，全部通过。
> ② **NSIS**：发布工作流从无版本的 `choco install nsis` 改为上游稳定 NSIS **3.13** 安装包，
> 钉住 SourceForge 资产 SHA-256 `DB9A1038…52A3`，安装后以 `makensis /VERSION` 精确比对；
> 本批只做 Windows 腿的静态接线，不在 Linux 上伪造安装产物。
> ③ **AppImage**：稳定 `appimagetool 1.9.1` 与 type 2 runtime `20251108` 的版本、
> URL、资产摘要与签名材料继续由 `appimage-toolchain.json` 单一发布；freshness 新增
> `packaging_tools` 源，NSIS 与该两项工具不再游离于台账之外。
> ④ **依赖配套复查**：四份 Cargo 锁 `cargo update --dry-run` 后，workspace 与 Lumen
> `ui-preview` 的 `rustls` 同升 **0.23.47**；`accesskit→Bevy`、`wgpu/naga→Iced`、
> ICU→Boa、`matchit→axum` 保持显式 allowlist。旧 `crypto-common` 支线的 `0.1.7` 会把
> `generic-array` 从 `0.14.9` 降到上游精确要求的 `0.14.7`，四锁审计保留 Cargo 当前配套解析。
> `cargo-zigbuild` 的实际安装版本进入交叉检查，`cargo-apk` 在独立安装根核对精确版本，
> Linux ARM64 交叉入口拒绝版本漂移，旧版 Bevy APK 诊断入口执行自己安装的 `cargo-apk`。
> ⑤ **证据（L）**：`test_android_sdk_addon_pins.py` **9/9**；`android-toolchain.py self-test`
> PASS；`dependency-freshness-guard --self-test` **18/18**、enforce **8 sources / 157 entries /
> 7 allowlist / 0 findings**；`cross-check.sh` 两条 aarch64 腿通过且 `--locked`；
> `test_linux_packaging.py` **12/12**、Linux 资产校验 **17/17**；license guard
> `checked=9 / violations=0`；两个 workflow YAML、shell 语法与 `git diff --check` 通过。
> ⑥ **诚实边界**：Windows NSIS 真安装/卸载与签名仍未在本机执行；Android 三 flavor
> `assemble*Release`、emulator interaction 与 lint 仍归 `REL-0719`；ARM64 AppImage
> 尚无本机执行回执；真实产品 ELF 的 glibc 符号与安装启动冒烟仍归 `REL-0721`。

## 12.146 0.70 Iced 连接页/二维码与 Bevy 能力消费（3条待统一批次销账；b325 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0717` | `Integrated` / P1 | 2 | `infiltrator-presentation::connection_page_chrome` + `infiltrator-iced` 连接页五个控件带（tabs/grouping/search/morphology/close-filtered）与 traffic/chooser 双 placement | 无  [release: 0.70] [surface: iced] [class: feature] |
| `FLPARITY-054` | `Integrated` / P1 | 8 | `infiltrator-bevy-ui`（配额卡内 owner profile 订阅表 + `NavigationCapabilityMirror` 行显隐与 active destination + 能力发布 Tools 条目用 typed `RouteChanged` 进入页面） | `SPACEUTIL-022`、`REL-0713`  [release: 0.70] [surface: bevy] [class: feature] |
| `FLPARITY-056` | `Integrated` / P2 | 6 | `infiltrator-presentation::profile_share_projection`（`qrcode 0.15.0` + `clash://install-config` 脱敏 URI）+ `infiltrator-iced` typed share 弹窗（`ProfileShareDialogState::{Closed,Open,Failed}`、`OpenShareQr`/`CloseShareQr`、订阅卡入口） | `FLCLASH-001`  [release: 0.70] [surface: iced] [class: feature] |

**`b325` 把 0.70 最后三条功能面收进交付待验证（16 pt / `Integrated`）**：
> ① `REL-0717`：连接页的 typed 宿主模型与 Iced 消费链已在位——`ConnectionControlBand` /
> `ConnectionControlStack` / `connection_page_chrome(tier)` 与 `ConnectionChooserPlacement` /
> `ConnectionTrafficPlacement` 由 presentation 单一发布；Iced 只按 `connection_control_stack`
> 逐带组装 rows，`column_chooser_mounted` / `grouping_control_mounted` 两个挂载规则也已从视图
> 迁回 owner；视图不再持有 `is_narrow()` 分支或本地挂载规则。定向 nextest **52/52**，
> `iced-connection-view-guard --self-test` **25/25** + enforce 0。
> ② `FLPARITY-054`：Bevy 配额卡新增 owner-backed profile 订阅表（`OverviewSubscriptionTable`
> 按快照 revision + locale 增量重建表体，`OverviewSubscriptionTableBody` 限定退役范围；
> 行数据只读 `SurfaceSnapshot.pages.profiles.data`，流量文案复用 presentation
> `profile_metadata_projection` 与 shared byte formatter）；shell 新增
> `NavigationCapabilityMirror`，sidebar/dock 的可见性与 active destination 只读
> `SurfaceSnapshot.navigation_capability` 的 typed readback，未观测时诚实回退静态注册表；
> Tools 页改为渲染 owner 发布的 `tool_entries`，每行是官方 `Button` + `ToolEntryButton`,
> `Activate` 只发既有 `RouteChanged`。
> ③ **证据（L）**：Bevy `--features capture-tools` nextest run
> `dfbd5c92-45ad-4783-afbc-cadc4cc46efb` 定向 4/4；全包 **866/866 passed / 0 skipped**；
> `cargo clippy -p infiltrator-bevy-ui --all-targets --features capture-tools -- -D warnings`
> RC=0；`bevy_bsn_guard` scanned=422 violations=0、`bevy_rem_guard` violations=0 drift=0、
> `line-guard` 3115 files / 0 violations；Iced `profile_page_intent_tests` 的未使用 `Task`
> 警告同批收口；连接定向 nextest **52/52** 与 guard 25/25 + enforce 0。
> ④ `FLPARITY-056`：presentation 新增唯一 `ProfileShareQrProjection`——输入是 owner 发布的
> `ProfileSnapshot`，用 `ProfileSharePayload::of` + `ProfileShareFormat::QrCode` 生成
> 脱敏后的 `clash://install-config?...`，再用 `qrcode 0.15.0` 生成带 quiet zone 的矩阵；
> 本地配置或空 URL 返回 typed `Unsupported`；Iced 只把投影画成弹窗，不重复编码。
> presentation 定向 **3/3**、Iced QR 过渡 **2/2**、Iced 全包 **640/640**；
> `shared-copy-guard` keys=32 total=0、`i18n-guard` total=0。
> ⑤ **诚实边界**：三条都尚未真实像素重采——Bevy 190 帧与 Iced 194 帧仍归 `REL-0711` /
> `REL-0712`，standard/compact 双视口回执未取得前不得写「完整」；全仓
> `cargo nextest --workspace`、clippy `--workspace` 与结构门全腿留统一验证批次；
> 三 flavor Android release 归 `REL-0719`；SemVer baseline 仍归 `REL-0768`。

## 12.147 0.70 composition Tokio runtime 析构安全（1条待统一批次销账；b326 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0776` | `Integrated` / P0 | 1 | `infiltrator-composition`（`TokioApplicationRuntime.runtime` 改为 `ManuallyDrop<Runtime>`，`Drop` 走 `shutdown_background()`；新增 async-context drop 回归测试） | 无  [release: 0.70] [surface: host] [class: bug] [fix-by: 0.71] [arch: no] |

**`b326` 修掉 Linux staged smoke 暴露的真实生命周期缺陷**：
> ① **现象**：deb 安装后的 Iced 首次启动在 `DesktopProductSession::open` 的
> `install_command_handler` 替换旧 `CommandApplication` 时 panic：
> `Cannot drop a runtime in a context where blocking is not allowed`（tokio
> `runtime/blocking/shutdown.rs:51`）。根因是旧 facade 的 `TokioApplicationRuntime`
> 在 `block_on` 的异步上下文里同步析构了独立 runtime，不是安装包或合成器故障。
> ② **收口**：composition adapter 持有 `ManuallyDrop<Runtime>`，唯一析构路径调用
> `shutdown_background()`；runtime 析构不再阻塞当前 executor，也没有在 UI 层加
> fallback 或标志位。测试 `runtime_can_drop_inside_an_async_context` 在真实 async
> 上下文里构造并 drop adapter。
> ③ **证据（L）**：`cargo nextest run -p infiltrator-composition --locked --no-fail-fast`
> **69/69 passed / 5 skipped**。同一修复后的产物已用于三产品 Linux staged smoke；
> 全仓 nextest/clippy 与结构门仍留统一批次。

## 12.148 0.70 Slint 证据原因清理（1条；b326 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0772` | `Integrated` / P2 | 1 | `scripts/parity/feature_evidence.tsv` + `resolve_surface_evidence` 结构解析（删除 54 行已过期的 Slint contract 原因，保留业务描述；`shell-keyboard-focus/slint/scenario` 维持 1 个诚实 pending） | `REL-0710`、`REL-0729`  [release: 0.70] [surface: slint] [class: evidence] |

> **证据（L）**：`python3 scripts/parity/resolve_surface_evidence.py --structure-only`
> → `status=pass anchors=359 cells=180`；`parity-reference-guard --mode enforce`
> → `cells=180 ready=102 findings=0`。本批未运行完整像素 resolver，也没有伪造 PNG。

## 12.149 0.70 Linux TUN/真实桌面 target 腿（1条待统一批次销账；b327 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0775` | `Integrated` / P1 | 2 | `scripts/linux-tun-probe.sh` + `scripts/linux-tun-probe.py` + `scripts/platform/evidence/linux.json` + 平台矩阵（typed Linux TUN 探针：锁定 Mihomo SHA-256、`getcap` capability、临时 controller PATCH/readback；`Proven`/`PermissionRequired`/`Unsupported`/`ExternalTunConflict` 四态；target 腿与平台矩阵同源） | `REL-0721`  [release: 0.70] [surface: host] [class: feature] |

**`b327` 交付 Linux TUN/真实桌面 target 腿**：
> ① **真正找到的问题**：`linux.json` 的 target 腿只有一句「真实桌面/TUN 无证据」，
> 没有可复跑的 typed 探针，也没有区分「缺 capability」「外部 TUN 冲突」「核心不支持」与
> 「已观察接管」；虚拟合成器的托盘/通知回执因此容易被误读成真实桌面证明。
> ② **收口**：新增 `scripts/linux-tun-probe.sh` + `.py`，先核对锁定 Mihomo
> `v1.19.34` 的 Linux amd64 SHA-256，再用 `getcap` 观察 `cap_net_admin,cap_net_bind_service+ep`；
> 有 capability 时启动临时 config/controller，PATCH `tun.enable=true` 并 GET readback，四态穷尽；
> 无 capability 时只返回 `PermissionRequired`，不通过 `pkexec` 提权、不改宿主 capability。
> `linux.json` target 腿改为运行该探针，平台矩阵同源重生成。
> ③ **证据（L）**：`bash -n`、`--self-test`、真实探针均 exit 0；真实结果
> `PermissionRequired`，digest `e1140de751b2848973350edcf0ba32d37a1a8ea5833019d8eb6af67151ed4f7a`，
> capabilities `none`；`evidence_model --check`、`platform-evidence-guard --enforce`、
> `mihomo-evidence-guard` self-test/enforce 全绿。自测另覆盖默认 summary 路径与目录拒绝，
> 防止 PermissionRequired 路径以 traceback 退出。
> ④ **诚实边界**：真实 TUN 流量接管、真实桌面会话与 Bevy/Slint target 行为仍未证明；
> `linux.json` target 保持 `Unsupported`，`desktop-smoke` 的私有虚拟合成器/托盘/通知回执不计入
> TUN 或真实桌面证明。全仓 nextest/clippy 与结构门留统一验证批次。

## 12.150 0.70 Bevy Tools typed 三分区（1条待统一批次销账；b327 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0773` | `Integrated` / P1 | 2 | infiltrator-presentation + infiltrator-bevy-ui + shared 文案（`tools_page_projection` 三分区模型；Bevy Tools 页只消费模型并派发既有 route；不可用设置行 typed 文案且无按钮） | `FLPARITY-054`  [release: 0.70] [surface: bevy] [class: feature] |

**`b327` 交付 Bevy Tools 三分区**：
> ① **真正找到的问题**：上游 pinned FlClash `be847366` 的 `tools.dart` 是
> dynamic entries / Settings / Other 三分区，本仓 Bevy Tools 页只把 owner `tool_entries`
> 平铺；设置控件与 Other 分区没有 typed 宿主，页面也没有可复用的分区规则。
> ② **收口**：presentation 新增 `ToolsPageModel`/`ToolsSectionKind`/`ToolsPageRow`/
> `ToolsPageAvailability`：Navigation 只来自 owner `tool_entries` 并剔除 About/Disclaimer/
> Licenses（避免与 Other 重复）；Settings 固定 7 行，Locale/Theme/General 映射既有 Settings
> route，Hotkey/Access/Backup/Advanced 为 typed `Unavailable(reason)`；Other 固定
> Disclaimer/Licenses/About。Bevy `tools_page_from_model` 只渲染模型，可用行发既有
> `RouteChanged`，不可用行不挂按钮、不发 intent。
> ③ **证据（L）**：`infiltrator-presentation` nextest **463/463**；
> `infiltrator-bevy-ui --features capture-tools` nextest **869/869**；
> 两包 `clippy --all-targets -D warnings` RC=0；定向两条 Bevy headless 断言分区顺序、
> Other 去重、可用行路由与不可用行无控件。
> ④ **诚实边界**：未重采像素；Bevy 190 帧与双视口回执仍归 `REL-0711`；全仓 nextest/clippy
> 与结构门留统一验证批次。

## 12.154 0.70 Iced 公网 IP 单 owner（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0781` | `Integrated` / P1 | 2 | infiltrator-iced + infiltrator-application（`FetchIpInfo` 改为 typed `RefreshPublicIpProbe` + Core readback，删除 `crate::network::application()` 自建 `NetworkApplication` 探针；admin 若需也复用同一 owner） | `REL-0779`  [release: 0.70] [surface: iced] [class: architecture] [arch-by: 0.73] |

**`b328` 交付 Iced 公网 IP 单 owner**：
> ① **真正找到的问题**：Iced 的 `src/network.rs` 自建 `NetworkApplication` 作为第二份公网 IP 探针，
> 与 `CoreApplication` 的 `PublicIpProbeApplication`（`REL-0779` 的唯一 owner）并存，同一份公网 IP
> 事实有两个真源。
> ② **收口**：删除 `crates/infiltrator-iced/src/network.rs`；`Message::FetchIpInfo` 经产品命令
> ingress 只发 typed `CommandIntent::RefreshPublicIpProbe`，公网 IP 只从 `SurfaceSnapshot.public_ip`
> 读取；`host.rs::public_ip_probe` 等自建探针路径清零。`rg 'NetworkApplication' crates/infiltrator-iced`
> 生产路径零命中（仅 `ui_wave5.rs` 的无关 `PrivilegedNetworkApplication`）。
> ③ **证据（L）**：`cargo nextest run -p infiltrator-iced --no-fail-fast` **643 passed / 0 failed**；
> `cargo clippy -p infiltrator-iced --all-targets -- -D warnings` RC=0；
> `cargo fmt -p infiltrator-iced -- --check` RC=0。
> ④ **诚实边界**：未采像素（归 `REL-0712`）；本条不声称 admin 侧复用 owner 已落；全仓 `--workspace`
> nextest 与结构门留统一验证批次。

## 12.155 0.70 IP 质量 typed 命令与三桌面 UI 触发（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0782` | `Integrated` / P1 | 2 | infiltrator-contract + infiltrator-application + 三桌面 UI（typed IP 质量 probe 命令与 UI 触发：`RefreshIpQuality { ip: Option<String> }`；handler 使用共享 `IpQualityApplication`，UI 只发 intent/读 snapshot，不直接发 HTTP） | `REL-0778`  [release: 0.70] [surface: mixed] [class: feature] |

**`b328` 交付 IP 质量命令与三桌面触发**：
> ① **真正找到的问题**：`REL-0778` 接上了生产 adapter 与 `SurfaceSnapshot.ip_quality`，但没有触发
> 路径——`IpQualityApplication` 只被 surface reader 持有，快照永远停在 `Probing`/`Unsupported`，
> UI 拿不到任何可用状态。
> ② **Core 收口**：contract 新增 `CommandIntent::RefreshIpQuality { ip: Option<String> }`
> （`CommandKind::Network`、`HostOnly(Capability::Speedtest)`，与既有 `RefreshPublicIpProbe` 同级，
> 两者都是「对出口 IP 发一次网络测量」）；`IpQualityApplication::refresh` 统一走
> `ForceBypassCache`，`None` 探活动出口、`Some(ip)` 探指定地址；`CommandApplication::with_ip_quality`
> 共享同一实例。桌面组合根经 `SurfaceEngines.ip_quality` 把**同一个** `IpQualityApplication`
> 同时给命令 facade 与 surface reader，不建第二份缓存。
> ③ **三桌面触发**：**Iced** `Message::RefreshIpQuality` 走 typed 命令，`Probing` 时拦截；**Bevy**
> Overview 公网 IP 卡拆成两个独立按钮（公网 IP 刷新 + IP 质量刷新），新增
> `sync_ip_quality_refresh_disabled` observer 把 `ButtonDisabled` 与 SDK `InteractionDisabled`
> 同帧迁移，并修正 restamp 对 `IpQualityTextKind::Reason` 的投影；**Slint** Runtime 遥测面板按
> `IpQualityStatus` 投影按钮文案与可用性，点击只派发 `RefreshIpQuality { ip: None }`。三面都不直接
> 发 HTTP、不本地缓存质量结果。
> ④ **证据（L）**：`infiltrator-application` `ip_quality_command_tests` **7 passed**；
> `cargo nextest -p infiltrator-bevy-ui --features capture-tools` **873 passed / 0 failed**；
> `cargo nextest -p infiltrator-iced` **643 passed**；`cargo nextest -p infiltrator-slint` **406 passed**；
> 三包 `clippy --all-targets -D warnings` RC=0；`cargo fmt --check` RC=0。
> ⑤ **诚实边界**：本机没有真实 IP 质量端点，`Unsupported` 是唯一被真实执行的形态；三表面像素回执
> 仍归 `REL-0710/0711/0712`；Bevy 卡片新增一个公网 IP 刷新按钮会改变该卡布局，其像素回执同样归
> `REL-0711` 重采；全仓 `--workspace` nextest 与结构门留统一验证批次。

## 12.156 0.70 geo 生产源与 GlobeObservation 投影（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0777` | `Integrated` / P1 | 3 | infiltrator-core + infiltrator-composition + infiltrator-desktop + infiltrator-bevy-ui（可配置 GeoIP/operator 坐标 → `GeoObservationPort` 生产 adapter；composition 注入并发布 Bevy `GlobeObservation`；无源时 typed `Unsupported`，禁止猜坐标） | `REL-0742`  [release: 0.70] [surface: mixed] [class: feature] |

**`b328` 交付 geo 生产源与生产投影**：
> ① **真正找到的问题**：`REL-0742` 只建了 contract/port/application 三层，
> `build_geo_observation_application()` **全仓零调用者**，`SurfaceSnapshot` 没有 geo 字段，
> Bevy 的 `GlobeObservation` 只被测试插入——地球页在生产里永远是 `Unobserved` 空态。
> ② **Core 源**：`infiltrator-core/src/geo_io.rs` 新增 `ConfiguredGeoObservationPort`：
> 读 operator JSON（节点 id/label/kind/lat/lon/precision/source + links），坐标经
> `GeoObservationPoint::new` 校验（非有限/越界 → `Unknown { SourceEmpty }`，绝不伪造）；
> `precision = country` → `Unknown { CountryOnly }`；悬空 link → `PortError::Failed`（fail closed）；
> 文件缺失 → typed `Unsupported`；revision 每次观察单调递增。6 条测试覆盖缺文件、city 点、
> country-only、越界坐标、悬空 link 与 revision。
> ③ **生产投影**：contract `GeoObservationReadback` 增加 `Default = Unobserved{NotObserved}`，
> `SurfaceSnapshot` 新增 `#[serde(default)] geo_observation`；`CoreApplication` 新增
> `install_geo_observation_application` 唯一 owner；`ProductSurfaceReader::with_geo_observation`
> 在 `read()` 里按当前 core scope 调 `observe()`，无 owner 时发布 typed `Unsupported`；
> 桌面组合根用 `home_dir()/geo-observations.json` 构造 `ConfiguredGeoObservationPort` 并装入 Core；
> Bevy `replay_surface_snapshot` 把 `snapshot.geo_observation` 写入 `GlobeObservation` 资源，
> `publish_globe_observation` 再投影为 `GlobeDataUpdated`。
> ④ **证据（L）**：`infiltrator-core` `geo_io` **6/6**；`infiltrator-composition` geo 投影
> **2/2**（有 owner → `Observed` + 1 个 plottable；无 owner → `Unsupported`）；
> `cargo nextest -p infiltrator-contract -p infiltrator-application -p infiltrator-composition
> -p infiltrator-desktop` **1788 passed / 5 skipped**；`cargo nextest -p infiltrator-bevy-ui
> --features capture-tools` **874/874**；六包 `clippy --all-targets -D warnings` RC=0；
> `cargo fmt --check` RC=0。
> ⑤ **诚实边界**：本机没有 operator geo 文件，生产路径实际发布 typed `Unsupported`（这是正确
> 的 fail-closed 形态）；GeoIP 数据库/HTTP 解析器仍可作为同一 `GeoObservationPort` 的后续 adapter，
> 不在本条伪造；地球页像素回执归 `REL-0711`；全仓 `--workspace` nextest 与结构门留统一批次。

## 12.151 0.70 IP 质量生产 adapter 与 SurfaceReader 注入（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0778` | `Integrated` / P1 | 3 | infiltrator-ports + infiltrator-application + infiltrator-desktop + infiltrator-composition（`IpQualityProbePort` 可配置 HTTP adapter；注入 `IpQualityApplication` 并写 `SurfaceSnapshot.ip_quality`；无 endpoint/凭据时 typed `Unsupported`） | `FLPARITY-001`（归档声明需复核）  [release: 0.70] [surface: mixed] [class: feature] |

**`b328` 交付 IP 质量生产 adapter**：
> ① **真正找到的问题**：`IpQualityProbePort` 与 `IpQualityApplication` 在契约/端口/应用层都已存在，
> 但生产侧没有可配置的 HTTP adapter，`infiltrator-desktop` 也没有把 application 装进
> `CoreApplication` 与 `ProductSurfaceReader`——`SurfaceSnapshot.ip_quality` 在真实产品里恒为
> `Unsupported`，地球页与 IP 质量徽标拿不到任何数据，接口是空壳。
> ② **自底向上收口**：`infiltrator-core/src/ip_quality_io.rs` 落地生产 `HttpIpQualityProbe`
> （`IpQualityEndpoint::new` 校验 scheme 与非空 token、typed 失败分类：`Network`/`InvalidInput`/
> `Unsupported`），`infiltrator-ports/src/ip_quality.rs` 只持端口面；`IpQualityApplication` 成为唯一
> owner，`ProductSurfaceReader::with_ip_quality` 只读其快照投影，UI 不直接发 HTTP、不缓存第二份结果。
> `infiltrator-desktop/src/surface.rs:256-269` 按 `INFILTRATOR_IP_QUALITY_ENDPOINT` 与
> `INFILTRATOR_IP_QUALITY_TOKEN` 构造端点，缺端点时 `HttpIpQualityProbe::unconfigured` 并回 typed
> `Unsupported`，不伪造数据。
> ③ **证据（L）**：`cargo nextest -p infiltrator-core -p infiltrator-application -p infiltrator-composition`
> **1082 passed / 9 skipped**；`cargo clippy -p infiltrator-core -p infiltrator-application -p
> infiltrator-composition -p infiltrator-desktop --all-targets -- -D warnings` **RC=0**
> （修掉一处测试内 `&format!` 的 `needless_borrows_for_generic_args`）。
> ④ **诚实边界**：本机没有配置真实 IP 质量端点，`Unsupported` 分支是唯一被真实代码路径执行的形态；
> 真实端点的抓取回执留统一验证批次或外部环境。UI 触发（typed `RefreshIpQuality` 命令）归 `REL-0782`，
> 像素回执归 `REL-0710/0711/0712`。

## 12.152 0.70 公网 IP 注入 SurfaceReader（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0779` | `Integrated` / P1 | 1 | infiltrator-desktop + infiltrator-composition（把既有 `HttpPublicIpProbe` 经 `PublicIpProbeApplication` 注入 `ProductSurfaceReader`，Bevy/Slint 的 `SurfaceSnapshot.public_ip` 不再恒 unsupported） | 无  [release: 0.70] [surface: mixed] [class: feature] |

**`b328` 交付公网 IP 注入**：
> ① **真正找到的问题**：`HttpPublicIpProbe` 早已存在并被 `infiltrator-desktop/src/storage.rs` 使用，
> 但 `ProductSurfaceReader` 从不持有它，`SurfaceSnapshot.public_ip` 对 Bevy/Slint 恒为
> `Unsupported`，而 Iced 又在自己的 `network.rs` 里自建第二份 `NetworkApplication` 探针
> （第二业务真源，见 `REL-0781`）。
> ② **收口**：`CoreApplication` 新增 `PublicIpProbeApplication` 作为唯一 owner，命令面与
> `ProductSurfaceReader` 共用同一实例；`ProductSurfaceReader::with_public_ip_probe` 只投影
> `public_ip` 到快照，桌面组合根把 `HttpPublicIpProbe::with_default_client()` 注入两处。
> ③ **证据（L）**：`infiltrator-composition` 新增 `surface_reader_public_ip_tests.rs` 回归（注入探针后
> 快照携带公网 IP，未注入时 typed `Unsupported`）；与 §12.151/§12.153 同批
> **1082 passed / 9 skipped**，四包 clippy `-D warnings` RC=0。
> ④ **诚实边界**：Iced 侧的第二 owner 收敛归 `REL-0781`（本条只保证桌面组合根单一注入）；
> 未做真实公网抓取的外部回执，像素归 `REL-0710/0711/0712`。

## 12.153 0.70 七日流量历史 owner 与 UI 消费（1条待统一批次销账；b328 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0780` | `Integrated` / P1 | 3 | infiltrator-application + infiltrator-composition + infiltrator-slint + infiltrator-bevy-ui（7 日流量历史 owner：按小时聚合、发布 `TrafficHistorySnapshot`、`ClearTrafficHistory` 同源清空；UI 不本地累计） | `SLINT-007`（归档声明需复核）  [release: 0.70] [surface: mixed] [class: feature] |

**`b328` 交付七日流量历史 owner**：
> ① **真正找到的问题**：流量历史只在 UI 侧有演示数据，没有 Core owner：没有按小时聚合、没有
> 单调 revision、`ClearTrafficHistory` 之前无真实数据可清，Slint/Bevy 的日/周柱状图只能吃 demo。
> ② **自底向上收口**：`infiltrator-application/src/traffic_history_application.rs` 成为唯一 owner，
> 由 `CoreApplication::install_traffic_history_application` 安装、`CommandApplication::with_traffic_history`
> 共享同一实例（`infiltrator-desktop/src/composition.rs:638` 注释即钉住这一约束：清空清的是真数据）；
> `ProductSurfaceReader` 从 `traffic_waveform` 增量喂历史并投影 `TrafficHistorySnapshot`，
> 清空经 typed `ClearTrafficHistory` 走同一 owner，UI 不做本地累计、不自建第二份缓存。
> ③ **证据（L）**：`infiltrator-application` 新增 `command_application_traffic_history_tests.rs`
> （清空后读回归零、未安装时 typed `Unsupported`）；与 §12.151/§12.152 同批
> **1082 passed / 9 skipped**，四包 clippy `-D warnings` RC=0。
> ④ **诚实边界**：Slint/Bevy 的柱状图与质量徽标像素回执仍归 `REL-0710/0711`；本条未采像素、
> 未跑全仓 `--workspace` nextest 与结构门全腿，留统一验证批次。

## 12.157 0.70 表面验收工具硬门与锚点迁移（1条待统一批次销账；b329 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0783` | `Integrated` / P0 | 2 | scripts/parity（`accept_surface_interactions.py` + `resolve_surface_evidence.py` + `feature_evidence.tsv`） | 无  [release: 0.70] [surface: infra] [class: bug] [fix-by: 0.71] [arch: no] |

**`b329` 交付表面验收工具硬门**：
> ① **真正找到的问题**：`shell-keyboard-focus` 是共享窗口外壳业务，已被
> `generate_unified_matrix.NON_RENDERED_SHARED_FEATURES` 排除在渲染矩阵外，但 acceptance 仍为它生成
> `interaction` 行，capture-iced 以「interaction is not a parity feature」拒绝整批；`resolve_surface_evidence`
> 又在单面验收中判决所有 `ready` 面的像素，导致只采 Iced 的运行被 Bevy/Slint 的未采集事实永久判红；
> `--reclassify` 在新目录重做 discovery，等于把整套测试目标重编译一遍；`dns-hosts-editor` 的
> contract 锚点仍指向迁移前的 `infiltrator-domain` 测试，而解析器早已迁到 `mihomo-config`。
> ② **收口**：非渲染共享外壳业务不再生成捕获行；单面 acceptance 只判决范围内的 `ready` 格，
> 范围外只进 `out_of_scope_findings`；`--reclassify` 复用上一轮 discovery（除非显式重跑 anchors）；
> anchor discovery 也只遍历本次选中的表面，单面运行不再编译另外两面的测试目标；
> `dns-hosts-editor` 两条 contract 锚点改为
> `mihomo-config::profile_section_parser::tests::*`。
> ③ **证据（L）**：`test_accept_surface_interactions.py` **21/21**、`test_resolve_surface_evidence.py` **10/10**；
> Iced 子集 `overview-topology-drilldown` + `doctor-repair-progress` 的 dual-viewport 像素 **4/4 certified**；
> `--reclassify` 不再触发 Slint 测试目标重编译。全量 closure 仍归 `REL-0710/0711/0712`。
> ④ **诚实边界**：本条只修工具判据，不替代任何真实像素；全量三表面 acceptance 仍须逐面跑完。

## 12.158 0.70 兼容 patch 波与 BOM 门禁（1条待统一批次销账；b329 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0784` | `Integrated` / P1 | 2 | Cargo.toml + Cargo.lock + scripts/quality（10 个兼容 patch + `tray-icon 0.28.0`；Compose BOM `2026.12.00`；freshness BOM 托管库判据） | 无  [release: 0.70] [surface: infra] [class: feature] |

**`b329` 交付兼容 patch 波**：
> ① **真正找到的问题**：`cargo update --dry-run` 已不再为 0，实际有 10 个同 semver 线的 patch 可升
> （`android_system_properties`、`anstream`、`anstyle` 四件、`colorchoice`、`futures-lite`、`muda`、`parlance`）；
> `tray-icon` 0.28.0 与 `muda` 0.22 配套；Compose BOM 已到 `2026.12.00` 而 freshness ledger 仍写
> `2026.11.01`；freshness guard 还要求 BOM 托管库必须写 `version.ref`，与 Gradle 的合法无版本写法冲突。
> ② **收口**：10 个 patch 写入 lock，`tray-icon` 声明升 `0.28` 并在 Windows target 验证 API；
> ledger 同步 `muda 0.22.1` / `tray-icon 0.28.0` / Compose BOM `2026.12.00`；guard 只对 BOM 未托管的库
> 要求 `version.ref`，并加两条 self-test 覆盖「BOM 托管可无版本」与「非 BOM 库仍须版本」。
> ③ **证据（L）**：`cargo update --dry-run` **0 packages**；freshness enforce **8 sources / 157 entries /
> 7 allowlist / 0 findings**、self-test **20/20**；`cargo check -p infiltrator-desktop --target
> x86_64-pc-windows-gnu --lib` RC=0（tray-icon 0.28 真实编译）。
> 同批把第三方声明文件里的 `parlance` 版本从 0.1.1 对齐到 lock 的 0.1.2，
> `license-guard` 回到 **9 licenses / 0 violations / 0 version-drift**。
> ④ **诚实边界**：accesskit、wgpu/naga、ICU、matchit、crypto-common 仍是上游 paired pin；
> 无 `vendor`、无 `[patch]`；像素需按新 lock 重采，归 `REL-0710/0711/0712`。

## 12.159 0.70 Windows 跨目标测试卫生（1条待统一批次销账；b329 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0786` | `Integrated` / P1 | 2 | infiltrator-iced + infiltrator-desktop（Windows all-targets 卫生：Unix-only kernel 测试/导入加 `cfg(unix)`、删除 iced 已不用的 `ksni`、删除 native tray 未用导入） | 无  [release: 0.70] [surface: iced] [class: bug] [fix-by: 0.71] [arch: no] |

**`b329` 交付 Windows 跨目标测试卫生**：
> ① **真正找到的问题**：`cargo check -p infiltrator-iced --target x86_64-pc-windows-gnu --all-targets`
> 在未改动的测试里报 `plant_runnable_fake_binary` 与 `ProfilesOperation` 未定义——前者是 Unix-only
> 辅助函数，调用它的 kernel 测试没有 `cfg(unix)`；后者被过度 `cfg(unix)` 导入。随后 Windows 侧还报
> `ksni` 是未使用依赖，而托盘 owner 已在 `infiltrator-desktop`。
> ② **收口**：kernel 测试与仅它使用的导入加 `cfg(unix)`，`ProfilesOperation` 导入恢复跨平台；
> 删除 `infiltrator-iced` 的 `ksni` 依赖；删除 `tray/native.rs` 未使用的 `TrayIconData` 导入。
> ③ **证据（L）**：`cargo check -p infiltrator-iced --target x86_64-pc-windows-gnu --all-targets` RC=0；
> `cargo check -p infiltrator-desktop --target x86_64-pc-windows-gnu --lib` RC=0。
> ④ **诚实边界**：只做了 `cargo check`，Windows `clippy --all-targets -D warnings` 与真实 NSIS 安装
> 仍留统一验证批次/斗战胜佛；本条不宣称 Windows 产物已可发布。

## 12.160 0.70 Iced 全量像素认证与 registry 重导（1条待统一批次销账；b329 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0712` | `Integrated` / P1 | 3 | infiltrator-iced + scripts/parity（Iced 59 业务 × 2 视口全量 acceptance；3 格 `implemented` → `ready`；194 帧 canonical 语料合并；别名与 registry 引用重导） | `REL-0729`、`REL-0701`、`REL-0783`  [release: 0.70] [surface: iced] [class: feature] |

**`b329` 交付 Iced 全量像素认证**：
> ① **真正找到的问题**：Iced registry 有 56 格 `ready`、4 格 `implemented`，194 帧 canonical 语料
> 已发布但从未跑过完整 interaction acceptance；`shell-keyboard-focus` 没有独立页面，却被旧矩阵
> 当作可渲染业务，导致 capture 拒绝；`doctor-repair-progress` 等 3 格只有行为锚点，没有双视口
> 像素回执。
> ② **收口**：`--all --surfaces iced` 跑 59 业务 × 2 视口，**118/118 cells certified、59/59 pairs**；
> `acceptance.json` `status=pass`、`invalid=0`、`dangling=0`、`unverified=0`。把 acceptance 的 118 张
> dark 业务帧合并进 canonical 194 帧语料（保留 64 张主题帧与 12 张诊断帧），
> `capture-corpus-integrity` findings=0、`screenshot-identity` 595 files / 0 violations；
> 将 `overview-topology-drilldown`、`editor-large-document-window`、`doctor-repair-progress`
> 升 `ready` 并由 exporter 写入双视口 full SHA-256；`shell-keyboard-focus/iced` 保持
> `implemented`（共享外壳 anchor-only，不伪造像素）。registry 现为 **Iced 59 ready + 1 implemented**。
> ③ **证据（L）**：acceptance run `.evidence/runs/b329-parity-iced-full2-closure`（118/118、59/59）；
> canonical corpus run `.evidence/captures/iced/20261203T063704Z_7fde75b9c686_dirty_3232551`
> （178 scenarios）；`space_utilization --surface iced --enforce` **194 frames / 0 violations**；
> `receipt-freshness` **0**；`parity-reference-guard` **180 cells / 105 ready / 0 findings**；
> `screenshot-identity` **0**；`capture-corpus-integrity` **0**。
> ④ **诚实边界**：acceptance 的 `source_coherence` 记录「pixels 来自采集时的 build，anchors 来自当前树」，
> 因为采集后又改了 docs/scripts（产品源码未变）；最终发布批次仍应在冻结树后重跑一次
> 三表面 acceptance。Bevy/Slint 的 46 个范围外 `ready` 格只报告，不判决。

## 12.161 0.70 冻结树三表面认证、page-chrome 消费与证据包（6条待统一批次销账；b330 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0710` | `Integrated` / P0 | 6 | infiltrator-slint + scripts/parity（Slint 59 业务 × 2 视口冻结树 acceptance：118/118 cells、59/59 pairs；211 帧 canonical 语料全部重采为 0.70.0 树；registry 59 ready + 1 anchor-only pending） | `REL-0701`、`REL-0729`、`REL-0750`  [release: 0.70] [surface: slint] [class: feature] |
| `REL-0711` | `Integrated` / P0 | 4 | infiltrator-bevy-ui + scripts/parity（Bevy 59 业务 × 2 视口冻结树 acceptance：118/118 cells、59/59 pairs；190 帧 0.70.0 语料；`shell-keyboard-focus` 保持 anchor-only） | `REL-0701`、`REL-0729`、`REL-0785`、`REL-0788`  [release: 0.70] [surface: bevy] [class: feature] |
| `REL-0785` | `Integrated` / P0 | 3 | infiltrator-bevy-ui + scripts/parity（`navigation_density` typed 密度、FramedPageCard/shell 几何收口；190 帧空间门 0 违规） | `REL-0711`、`SPACEUTIL-022`/`024`/`025`  [release: 0.70] [surface: bevy] [class: bug] [fix-by: 0.71] [arch: no] |
| `REL-0774` | `Integrated` / P1 | 3 | infiltrator-presentation + infiltrator-{iced,bevy-ui,slint}（presentation `PageChrome` 已由三表面生产消费：Iced Logs/Proxies/Connections、Bevy Logs、Slint Proxies 经宿主 typed 投影；无第二份折叠规则） | `REL-0717`  [release: 0.70] [surface: mixed] [class: architecture] [arch-by: 0.73] |
| `REL-0788` | `Integrated` / P0 | 2 | scripts/parity + 三桌面表面（冻结树 `--all --surfaces iced,bevy,slint`：354/354 cells、177/177 pairs；`source_coherence=[]`；语料/registry/alias 全部重导） | `REL-0710`、`REL-0711`、`REL-0712`  [release: 0.70] [surface: mixed] [class: evidence] |
| `REL-0789` | `Integrated` / P0 | 3 | scripts/parity + CI（`evidence_package.py` 最小文本证据包；package/frames/pairs 只入摘要不入 PNG；self-test 24/24；结构门与 tag parity 覆盖门） | `REL-0788`  [release: 0.70] [surface: infra] [class: evidence] |

**b330 交付（L）**：`cargo nextest run --workspace --no-fail-fast` **6507 passed / 15 skipped**；`cargo clippy --workspace --all-targets -- -D warnings`、`cargo fmt --all --check`、`cargo deny check advisories bans licenses sources` 全绿。冻结树 acceptance `.evidence/runs/b329-parity-frozen`：Iced/Bevy/Slint **354/354 cells、177/177 pairs**，`source_coherence=[]`、`receipt_failures={}`。语料重采为 Iced 194 / Bevy 190 / Slint 211 帧（0.70.0 树），`capture-corpus-integrity` 0、`screenshot-identity` 595/22/0、`receipt-freshness` 0、三面 `space_utilization --enforce` 0。`parity-reference-guard` 180 cells / 177 ready / 0。证据包 `.evidence/packages/b329-parity-frozen`（待首个 commit 后生成）。
**诚实边界**：`REL-0787` 仅 Compose 侧真实接入 typed 版本管理；Bevy/Slint Android flavor 尚未消费 install/activate readback，保持现在佛。Android release 签名、ARM64 真机 VPN 流量、Windows/macOS 产物仍归斗战胜佛。

## 12.162 CI 历史身份腿的检出深度（1条待统一批次销账；b331 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0790` | `Integrated` / P0 | 2 | `.github/workflows/{main-gate,test,bevy,parity,ecosystem-gate}.yml` + `scripts/quality/ci-trigger-guard.py`（跑历史身份守卫的 job 必须 `fetch-depth: 0`，并把该不变量做成机器红线） | `REL-0768`、`REL-0789`  [release: 0.70] [surface: infra] [class: bug] [fix-by: 0.71] [arch: no] |

**b331 交付（L）**：`v0.70.0` 的四次 `release` run（`47169182767`/`47169403254`/`47175426344`/`47206579900`）
与同期 `main-gate`（`47206570078`）全部失败，最后一次的唯二红腿是
`semver-compat-guard --mode check`（`tool_baseline_revision 1ec9082164a7 is not a commit in this repository`）与
`evidence_package.py --verify`（`packaged at commit 6735af37244a, which this repository does not contain`）；
同一棵树在本机 `--mode check` 与 `--verify` 均 RC=0——**这不是产品缺陷，是 CI 检出口径缺陷**：
`actions/checkout@v7.0.1` 默认 `fetch-depth: 1`，而这两条腿问的是「该 commit 是否在我们的历史里 /
打包 commit 是否为 HEAD 祖先」，浅克隆无法回答，于是把「本机绿、CI 红」变成恒态。
修复按事实分两处：① 五个会触达历史守卫的 job 显式 `fetch-depth: 0`
（`main-gate`/`test`/`bevy`/`parity` 跑 `check-structure.sh` 或 `--guards-only`，
`ecosystem-gate` 的 `semver-and-chaos` 用 `--mode tool` 把 `tool_baseline_revision` 交给
`cargo semver-checks --baseline-rev`）；`release.yml` 经 `uses: test.yml` 继承，
`release-neutral-crates.yml`/`android*.yml` 实测不触达这两个脚本，**不加无谓克隆成本**。
② 把不变量做成红线：`ci-trigger-guard.py` 新增 `shallow_checkout_problems()`——
逐 job 逐 checkout step 判定，只有 `fetch-depth: 0` 算真历史，注释行先剥离因此
「在散文里提到命令」不会被强制拉历史；实测对五个 workflow 逐个摘掉 `fetch-depth: 0` 都会咬，
对四个不需要历史的 workflow 永不报错。
**证据（L）**：本机 `git clone --depth 1` 复现两条红腿原文；同一仓库**全历史 clone** 下
`semver guard: OK (0 difference(s), 0 additive)` 且 `evidence packages: 1 package(s) verified`；
在全历史干净克隆里 `MUSICFROG_NO_COMPILE_GATE=1 bash scripts/quality/check-structure.sh`
→ **232 legs executed / 0 failed / 8 skipped**，`structure gate guard: 240 collector leg(s), reconciled, findings=0`；
`test_ci_trigger_guard.py` **36/36**（原 29 + 新 7：真实五门现状 0 违规、默认浅被拒、`fetch-depth: 50` 被拒、
`fetch-depth: 0` 通过、无历史命令的 job 不要求历史、注释提及不要求历史、摘掉真实 workflow 的 depth 会被咬）；
`ci-trigger-guard` enforce 0、`structure-gate-guard` 0、`line-guard` 0（3134 files）。
**诚实边界**：本批零 Rust／零 Kotlin／零像素／零 Gradle，只改 workflow 检出口径与一条 CI 守卫；
`fetch-depth: 0` 会让这五个 job 多拉约 600 MiB 历史，归属为**必要的身份成本**而非性能回归；
**同批取得 `C` 级证据**：push `eaa9fcd7` 的 `main-gate` run `47227580416` → **completed success**（8m16s），日志里两条原红腿已真实判定：`evidence packages: 1 package(s) verified`、`semver guard: OK (0 difference(s), 0 additive)`，`structure gate: 232 legs / 0 failed / 8 skipped`、`structure gate guard: 240 legs reconciled, findings=0`——本机绿与 CI 绿首次同源。

## 12.163 发布签名身份唯一化与作业 fail closed（1条待统一批次销账；b333 实现）

| ID | 状态 / 优先级 | points | owner | 依赖 |
| --- | --- | ---: | --- | --- |
| `REL-0760` | `Integrated` / P0 | 2 | `.github/workflows/release.yml` + `scripts/release_signing_identity.py` + `release/signing-identity.json` + `scripts/quality/release-signing-material-guard.py` + `scripts/blocked/release-keystore-evidence.sh` + L2 发布生态门禁 | 无（同时是斗战胜佛 `BANDROID-039.1` 取证的前提）  [release: 0.80] [surface: infra] [class: bug] [fix-by: 0.81] [arch: yes] [arch-by: 0.83] |

**b333 交付（L）**：按「底层先裁决」四阶推进，不在 workflow 里打补丁。

① **底层裁决——签名身份第一次有了唯一真源与 typed 状态**。新增 `release/signing-identity.json`：
`status` 是 `pending | established` 二态枚举（不是「有没有值」的隐式判断），唯一持有允许的签名证书 SHA-256。
`pending` 表示尚无持久 keystore，此时发布作业**必须拒绝发布**；`established` 表示已登记，每个产物在上传前必须比对。
证书摘要是公开信息（任何人可从已发布 APK 用 `apksigner verify --print-certs` 读出），入库不泄漏任何机密。

② **工具收口——`scripts/release_signing_identity.py` 成为证书摘要的唯一 parser**。
实测两处真缺陷：`keytool` 输出 `02:40:4F:C6…`（大写、冒号分组），`apksigner` 输出裸小写 hex；
旧脚本直接字符串相等比较 ⇒ **恒判「未用该 keystore 签名」**，该验证从未可用。
且 `apksigner` 的标签随 build-tools 版本变化（36.x `Signer #1 certificate SHA-256 digest:` →
钉死的 37.0.0 变成 `V2 Signer: certificate SHA-256 digest:`），旧 `sed -n 's/^Signer #1…//p'`
在**当前钉死版本下提取为空**，脚本改为 `[FAIL] apksigner could not read the signer certificate`。
`extract_digest()` 只接受标签后恰好 64 位 hex，并拒绝 SHA-1(40)/MD5(32)，格式再变会显式报错而非静默错值。
身份**只能由用户持有的 keystore 建立**（`--record --keystore … --alias …`，密码走环境变量）；
按 APK 反推被否决——那等于把某次侥幸签出的钥匙追认为永久身份。已建立后命令行换钥匙直接拒绝，须显式改文件。
密钥读回不再把口令放进 argv（改用 `keytool -storepass:env`，旧写法任何本地进程 `ps` 即可读到）。

③ **作业侧真 fail closed**。删除 `keytool -genkeypair` 兜底分支与仓库内写死密码
`musicfrog-release-ci`（`release.yml` 现零命中）；新增 `Require the release signing secrets`
置于 JDK/SDK/NDK 安装**之前**（L2 §5 第 1 条原本就要求「在昂贵的构建之前」，此前并未满足），
缺哪几项即 `::error::` 失败；新增 `Verify the release signing identity` 置于三 flavor APK
**上传之前**，逐产物比对台账；变量未传到该步骤时显式报错，不允许空值静默放行。

④ **机器红线**。`release-signing-material-guard` 从「只钉步骤顺序」扩到钉签名身份：
拒绝 `keytool -genkey` 兜底、拒绝字面量签名口令/凭据（`${{ secrets.X }}`、`"${VAR}"` 仍合法）、
要求 secret 门早于构建、要求身份校验晚于构建且早于 `Upload*`。
判定**按 job 切分**——按整份文件判定会把 `Upload Desktop Artifacts`（属 `build-desktop`，
本就应先于所有 Android 步骤）误判成违规，即把正确的 workflow 报成坏的。
planted 负例 5 → 14 项（新增字面量口令、secret 门缺失/滞后、身份步骤缺失/晚于上传、跨 job 不误报等）。

⑤ **假绿修掉**。`release-keystore-evidence.sh` 无 secret 分支不再打印
`the fail-closed path is verified`（它当时只证明了「没提供 keystore」），改为 `blocked_skip` 并交给守卫判定；
原「grep secret 名字出现在 workflow 里」的弱断言删除，改为直接调用上述守卫。

⑥ **不可撤回的历史伤害改为披露**。`historical_break` 记录两版已发布签名
（`v0.68.2` = `CN=Android Debug` / `5a66d92576b90d0a…`，`v0.68.7` = 兜底现生成 / `02404fc68553922d…`）；
`--release-notes-section` 由台账**生成**发布说明段落并接进 `Write release body`，
避免摘要出现第二份手写副本。

**证据（L）**：`release_signing_identity.py --self-test` **22/22**；`release-signing-material-guard --self-test` **14/14**
且 `--mode enforce` 对真实 workflow RC=0；把兜底原样塞回 `release.yml` → 守卫同时报
「generates a keystore with `keytool -genkey`」与「passes a literal signing password」两条、RC=1（已还原，零残留）。
跨工具一致性用**真产物**证明，非只靠夹具：从 `v0.68.7` APK 读回 `02404fc6…` 与台账登记值逐字符相等，
`v0.68.2` 读回 `5a66d925…` 亦相等；另建 keystore→签合成 APK→两侧读回同一 normalized digest
（覆盖 `Signer #1` / `V2 Signer:` / `V3.0 Signer:` 三种标签）。
临时克隆验证：`--record` 缺口令被拒、静默轮换被拒且文件未被改写、交叉校验不符被拒、正常建立 `status=established`。
`--verify` 在 `pending` 下对真实三 APK 返回「publish nothing rather than publish unverifiable APKs」RC=1；
置为 `established` 后匹配通过、摘要不符报「not a release of this project」。
结构门新增两腿（`--self-test` / `--check`），`structure-gate-guard` findings=0（240 → 242 腿）。

**待统一批次验证**：本批**零 Rust、零 Kotlin、零像素、零 Gradle**，只改 workflow、两个 Python 脚本、一份台账与 L2 文档；
`release.yml` 的真失败路径需要一次无 secrets 的 tag run 才能取证（`C` 级），本机不冒充；
身份登记的**钥匙来源**已由第三百三十四批次解决：Android release 证书本是自签名，
`scripts/release-bootstrap-keystore.sh` 在本机生成持久钥匙（落在仓库之外）并自动 `--record`，
台账现 `status=established`、唯一指纹 `a360de84d6f3c39c…`（与两把历史钥匙均不同，应当如此）。
`BANDROID-039.1` 的剩余阻塞因此**只剩一次 tag run**（把钥匙上交给仓库 secrets 后由发布作业取证），不再是「没有钥匙」；
`BANDROID-039.2` 本批不宣称解锁：它要「连续**两个**候选同指纹」，而新钥匙尚未签出任何一个正式候选，
且其升级腿仍受 ARM64 真机限制。
**第三百三十四批次已用真产物验通钥匙↔台账↔parser 三环（D）**：把已发布 0.68.7 APK 去签名后用新钥匙重签，
`apksigner` 读回 `a360de84d6f3c39c…` 与台账逐字符相等，`--verify` 对该产物 RC=0、对原始 0.68.7 产物 RC=1
（旧产物本就不是这把钥匙签的，拒判是正确语义而非回归）。Gradle 三 flavor 出包与上传前比对仍属受控 tag run 的 **C** 级面。
**诚实边界**：已发布的 0.68.2 / 0.68.7 无法追改签名，只能披露；本批修的是「此后不再发生」，不是「过去已抹平」。

## 12.164 NSH 第四桌面表面与 Overview 接线（1条待统一批次销账；b336 实现）

| `NSH-001` | `Integrated` / P1 | 3 | `crates/infiltrator-nsh` + 共享契约表面/导航/意图登记 + `infiltrator-shared` 未迁移页文案键 | 无  [release: 0.92] [surface: nsh] [class: feature] |

**b336 交付（L）**：NSH（Native Shell）0.9 纯 Rust 表面落地，不是演示壳。

① **契约层先裁决**：共享契约新增 typed `SurfaceKind::NshDesktop`；桌面导航目的地由既有注册表按新表面回答（含 Traffic 表面本地行），意图注册表纳入新表面，任何目的地都不在 NSH 侧重声明。
② **表面**：新 crate `infiltrator-nsh` 装配共享注册表的全量侧栏与导航栈；Overview 页渲染生命周期、路由意图、上下载速率与连接数、核心版本与启停控制，全部经既有共享投影与文案表（与 Iced 同源），未迁移页面显式呈现未迁移状态。
③ **宿主**：二进制经共享桌面产品会话打开真实 Core owner（与其它桌面表面同一装配路径），宿主在主线程排队、由根组件在引擎线程安装并发布首个快照；会话打开失败时窗口仍开、页面如实呈现未观测。
④ **证据（L）**：`infiltrator-nsh` nextest **8/8**（路由全量经共享导航 owner、未观测不冒充已停止、控制台不可用不冒充可启动、外表面快照被拒、typed 意图恰达宿主一次、无宿主时 Overview 如实未观测），contract 与 shared 定向全绿，Clippy `--all-targets -D warnings` RC=0，feature-matrix 守卫 12 crate 通过。
⑤ **诚实边界**：仅 Overview 一页消费真实事实，其余页面逐页迁移归 `NSH-002`；本批无像素回执，三表面 177 格认证不受本批影响（NSH 不在 0.70 认证面内）。

## 12.165 开机自启动 typed 契约与真实 owner 读回（1条待统一批次销账；b405 实现）

| `CORE-098` | `Integrated` / P1 | 3 | `crates/infiltrator-contract` + `crates/infiltrator-ports` + `crates/infiltrator-application` + `crates/infiltrator-composition` + `crates/infiltrator-desktop` + `crates/infiltrator-nsh` + `crates/infiltrator-slint`（开机自启动读写裁决：contract 定 typed 观察与 `SetAutostart` 意图，reader 改读真实 owner，两表面只消费 typed 路径） | `NSH-002`  [release: 0.72] [surface: core] [class: architecture] [arch-by: 0.72] |

**b405 交付（L）**：开机自启动是操作系统里的注册项，产品配置文件存不了它，因此它必须是宿主 owner 的事实，不能是 UI 的本地布尔。

① **契约先裁决**：`SettingsPageSnapshot.autostart` 由硬编码 `bool` 改为 typed 观察 `Option<bool>`（`None` = 宿主未应答，不等于「关闭」）；新增 typed 意图 `CommandIntent::SetAutostart { enabled }` 与回执 `CommandOutput::AutostartApplied { enabled }`，`validate_for` 校验回执与意图一致；`classify_command` 把它路由为 `HostOnly(Capability::Autostart)`，`command_name` 登记 `set_autostart`。
② **端口与 owner**：`infiltrator-ports` 新增 `AutostartPort`（读 `enabled` / 写 `set_enabled`），`infiltrator-application` 新增 `AutostartApplication`（把端口错误折成中性 `Failure`，写后回读宿主确认态）；桌面适配器 `DesktopAutostartPort` 复用 `infiltrator-shared::autostart` 的 Windows 注册表 / Linux XDG / macOS launchd 后端，条目名固定为 `MusicFrogInfiltrator`。
③ **reader 改读真实 owner**：`ProductSurfaceReader` 注入 `AutostartApplication`，Settings 页发布宿主确认态而不是占位 `false`；桌面 Mihomo / sing-box / Concord 三条 composition 均接同一 owner。
④ **两表面消费**：NSH Settings 的自启动行按压下发 `SetAutostart`（未观测时不可按）；Slint 的「开机自启」动作改走 typed 命令，不再由 UI 直接调用平台接口；Slint 投影优先取 typed 读回。
⑤ **证据（L）**：`infiltrator-application` 侧 3 条 owner 测试（写入/回读/拒绝）、`infiltrator-composition` 侧 2 条 reader 测试（已注册 = `Some(true)`、宿主不应答 = `None`）、`infiltrator-nsh` 侧 3 条无头行为测试（关闭态下发开启、开启态下发关闭、未观测不可按），全部与同一候选 SHA 同批运行。
⑥ **诚实边界**：本条只交付自启动一条读写链路；`CORE-099` 的内核通道切换、内核安装/激活/卸载、WebDAV 凭证与字段级合并仍在现在佛，未取得真实平台回执前不得宣称全平台等价。

## 12.166 契约缺位裁决与 typed owner 接线（1条待统一批次销账；b408 实现）

| `CORE-099` | `Integrated` / P2 | 3 | `crates/infiltrator-contract` + `crates/infiltrator-application` + `crates/infiltrator-composition` + `crates/infiltrator-desktop`（内核通道切换、内核安装/激活/卸载、WebDAV 凭证编辑与字段级三方合并的 typed 读回/意图/回执与 owner 接线） | `NSH-002`  [release: 0.72] [surface: core] [class: architecture] [arch-by: 0.72] |

**b408 交付（L）**：契约缺位不是 UI 可以自己猜的字段。每一条都先在 contract 定 typed 事实，再由 owner 写入后回读宿主确认值，surface 只消费回执。

① **内核通道切换**：`CommandIntent::SetCoreChannel` 携带 `ReleaseChannelId`，`CommandOutput::CoreChannelApplied` 回读 owner 实际写入的通道；`CoreSettingsApplication` 校验 ID 后写入、再读回，设置页发布 `core_channel_selection` typed 观察。
② **版本安装/激活/卸载**：`InstallCoreVersion` / `ActivateCoreVersion` / `UninstallCoreVersion` 分别路由到 `CoreBackend(Version(Install|Activate|Uninstall), Write)`；owner 通过既有 `VersionPort` 操作，并以 `CoreVersionApplied` 回读已安装版本与默认版本作为回执。
③ **WebDAV 凭证**：`SetWebDavCredentials` 携带公开字段与密码，密码仅写宿主 `SecureStore`，`WebDavCredentialsApplied` 回执只含公开字段与 `password_present`，快照只发布 `WebDavCredentialReadback`；无 URL 且启用时拒绝写入。
④ **字段级合并**：`ApplyFieldMerge` 经 `FieldMergeApplication` 逐字段裁决，`FieldMergeApplied` 回读已应用决策；重复字段名或空字段名拒绝。
⑤ **证据（L）**：application 侧 8 条 typed 测试 + composition 侧 1 条 reader 测试；六包 nextest 1320/1320（11 skipped）、Android nsh-ui 210/210（2 skipped）、clippy 在只豁免基线既有三条 lint 后 RC=0，line/i18n/shared-copy/version/ci-trigger/lock-sync 全绿。
⑥ **诚实边界**：`HOST-031` 的本地代码腿已成立，但标准/紧凑双视口像素回执属外部 E-2，未取得前不宣称完成；E-1～E-5 的安装/签名/真机回执仍未取得，不建发布分支、不打标签、不发版。
