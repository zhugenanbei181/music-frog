# 测试与证据

> 层级：L1

本文件是全仓验证命令和阶段门的唯一入口。Android 产品细节见 [Android 文档](android/docs/README.md)，平台现状见 [平台矩阵](docs/PLATFORM_MATRIX.md)，后端共用契约见 [CORE_BACKENDS.md](docs/CORE_BACKENDS.md)，发布生态门禁见 [RELEASE_ECOSYSTEM.md](docs/RELEASE_ECOSYSTEM.md)。

## 0.81 快速回归

```bash
cargo nextest run --locked -p infiltrator-nsh --no-default-features --build-jobs 4 --test-threads 4
cargo nextest run --locked -p infiltrator-slint -p infiltrator-desktop -p infiltrator-composition -p infiltrator-cli -p concord-driver --build-jobs 4 --test-threads 4
python3 -B -m unittest discover -s scripts/packaging_tests
python3 -B scripts/quality/android-product-identity-guard.py --release-tag v0.81.0
```

真实 Concord 测试须单独提供已核验的目标二进制，见[驱动回环测试](crates/concord-driver/README.md)与[桌面 owner 回归](crates/infiltrator-desktop/README.md)。前者只使用本机回环，后者使用私有配置目录；二者都不能证明 Android VPN 或两个 UI 已完成全量交互。以下旧批次截图与 0.71 回执不计作新产品证据。

## 0.81 非图形验收（不触发发布）

在干净检出的固定提交上执行。以下入口不启动 NSH/Slint、不读取现用配置，也不会运行发版工作流。Rust 和 nextest 依赖应已准备到本机缓存。

```bash
CANDIDATE_SHA="$(git rev-parse HEAD)"
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA"
# 只重跑某几类后端测试：
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA" --suite application --suite ios-host
# 在只含回环网卡的独立 Linux 验证环境内，显式提供官方锁定资产，不自动下载：
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA" --suite native --concord-binary /absolute/path/to/concord
```

`target/verify-080-backend/` 下保存按步骤拆分的日志及 SHA-256、执行命令、提交和源码树身份。普通套件不得把跳过的真实内核测试计为通过；`native` 单独运行真实 Concord 回环、桌面 owner 与 CLI 预检，行为由受控配置和连接证明，不连接公网节点。这不证明任一图形表面、实际移动设备、系统代理/TUN 或签名发行包就绪。针对当前批次的通过、未通过与前置条件见 [非图形验收记录](docs/BACKEND_VERIFICATION_080.md)。

## 0.81 Linux 原生窗口复验

[NSH 界面推进与实测](docs/NSH_MATURITY_080.md)记录固定源码、真实窗口与无头回放。[原生窗口命令](scripts/parity/README.md)只用于隔离回环环境，不代表设备、CI 或发版认证。

## 0.81 首轮交互验证（不触发发布）

从干净检出的 0.81 候选提交运行，传入从 GitHub 核对的完整 SHA。独立验证机须拉到包含 0.81 基线的历史；不用 `tag`、发布凭据或发行工作流。

```bash
python3 -B scripts/parity/pilot_080.py --sha "$CANDIDATE_SHA" --mode inspect
python3 -B scripts/parity/pilot_080.py --sha "$CANDIDATE_SHA" --mode headless
# 仅在真窗口取证依赖准备好后运行。同一批验证两种 UI 的标准、紧凑视口。
python3 -B scripts/parity/pilot_080.py --sha "$CANDIDATE_SHA" --mode certify
```

回执位于 `target/verify-080-pilot/`，绑定 SHA、源码树、平台和命令日志摘要。`inspect` 只列出 10 个优先业务的场景声明；`headless` 执行格式、声明、触发策略与 NSH 行为测试，不证明真窗口或 Slint 行为；`certify` 使用正式多端验收入口，40 个「业务 × UI × 视口」格缺一不可。任何一个模式都不证明全产品、安装包或目标设备通过。将命令接入获准的独立验证 runner 时，只读检出、保留运行号与回执，不推分支、创建标签或执行发布。

## 命令入口

- `bash scripts/test.sh`：先运行 `scripts/quality/check-structure.sh` 和共享 UI 证据解析，再运行 workspace `cargo nextest`。
- `bash scripts/test.sh --guards-only`：只运行质量守卫。
- `bash scripts/test-nsh.sh`：NSH 与 Slint 专项结构门、证据解析和 nextest。
- `bash scripts/capture-slint-matrix.sh`：Slint UI 独立无感后台截图矩阵取证。
- focused Rust 回归使用 `cargo nextest run --offline --locked -p <package> [test-filter]`。禁止使用裸 `cargo test`；test policy 会扫描并拒绝。
- Android flavors 在一个 Gradle 调用中验证，命令以 [Android 文档](android/docs/README.md) 为准；禁止把一次 flavor 的构建结果用于证明另一个 flavor。
- Android Core host mock/JVM 回归使用 `(cd android && ./gradlew :core-host-tests:test)`；该测试源集直接编译 app 中的 Core host 实现，不编译 NSH/Slint UI。
- `cargo nextest run --locked -p lurker-sandbox`：中性运行时的无头沙盒混沌矩阵，在四类确定性故障下断言 fail-closed、租约回收与自愈。
- `python3 scripts/quality/examples-guard.py --mode compile`：中性用例展厅的 CI 编译门，两套极简用例逐个编译；`--mode smoke` 运行唯一无显示依赖的终端用例。
- `python3 scripts/quality/semver-compat-guard.py --mode check`：已发布中性 crate 的 SemVer 兼容门（源码层）；`--mode tool` 追加 `cargo-semver-checks` 的类型检查分析；`--mode negative` 是守门负例。
- `python3 scripts/developer-journey-rehearsal.py --profile fast`：开发者全旅程演练与干跑审计，全链路预算五分钟。

### 依赖政策与工程约束守卫

这些守卫是纯离线的结构门，只读 TOML、源码与脚本文本，不编译、不联网，已在 `scripts/quality/check-structure.sh` 汇总：

- `python3 scripts/quality/dependency-policy-guard.py --mode enforce`：仓库根 `deny.toml` 与第三方声明 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) 的许可一致性、copyleft 禁止、来源与通配版本约束，并证明生态门禁里有 tag 门控的 `cargo deny check` 作业。
- `cargo deny check advisories bans licenses sources`：依赖政策的执行面，本机可复跑；公告库需要网络，其余检查只读锁文件。
- `python3 scripts/quality/toolchain-consistency-guard.py --mode enforce`：`rust-toolchain.toml` 与各 workflow、manifest 的 Rust 版本一致性，禁止浮动引用。
- `python3 scripts/quality/unsafe-traceability-guard.py --mode enforce`：unsafe 操作与 `scripts/quality/unsafe_inventory.json` 台账一致，缺 `SAFETY:` 说明的数量只能下降。
- `python3 scripts/quality/panic-boundary-guard.py --mode enforce`：`catch_unwind` 边界与 `scripts/quality/panic_boundary_inventory.json` 台账一致，且任何 profile 不得 `panic = "abort"`。
- `python3 scripts/quality/stdout-discipline-guard.py --mode enforce`：库层直接写标准输出的站点与 `scripts/quality/stdout_inventory.json` 台账一致，内层 crate 保持零打印。
- `python3 scripts/quality/build-surface-guard.py --mode enforce`：`build.rs` 与 `scripts/quality/build_surface_inventory.json` 台账一致，构建依赖与 manifest 一致，未声明的进程派生或文件写入被拒绝。
- `python3 scripts/quality/feature-matrix-guard.py --mode enforce`：`scripts/quality/feature_matrix.json` 与全部 `[features]` 表一致，脚本与 CI 的 `--features` 指向已登记特性。
- `python3 scripts/quality/mobile-cfg-discipline-guard.py --mode enforce`：跨平台条件编译纪律与诚实能力守卫，禁止平台排除通用主题/契约类型，强制公开 API 类型完整性与移动宿主能力诚实声明。
- `python3 scripts/quality/android-interaction-receipt-guard.py --mode enforce`：Android 双 flavor 模拟器交互回执验签门禁，校验每一步骤绑定 APK 摘要、业务 ID、证明发生过的 logcat 片段与相对噪声地板的像素差。
- `python3 scripts/quality/capture-corpus-integrity-guard.py --mode enforce`：三表面已发布截图语料与其索引必须是同一批次——索引每一行的像素必须存在且摘要、字节数、窗口尺寸逐项相符；矩阵每一行必须有回执。语料与索引分叉时两边都会咬：多余像素只能由 `scripts/quality/capture_corpus_debt.json` 的**计数上界**兜住，且只允许收紧（`--tighten-debt`），因此收口一条分叉只能靠真正重采，不能靠改台账。发布规矩只写在 `scripts/parity/capture_attempt.sh::sweep_unindexed_pixels()` 一处，三个采集脚本共用，守卫同时核对三处都消费它。
- `python3 scripts/quality/todo-status-freshness-guard.py --mode enforce`：任务看板的状态不得落后于它自己写入的归档台账。已归档的 ID 不得再占四板的状态表行；现在佛正文里以该 ID 开头的详情条目必须写明它是怎么结束的。批次历史行（`POINT_LEDGER`）豁免——那是叙述已经发生的事。立项动因是实测到的两条**过期待办**：`FLCLASH-001` 已归档，条目却仍写「待独立 Core 批次收口」并规定要新增 `ConnectionOperation::ResetStatistics` + 铺 adapter 矩阵，而 L3 参照基准明确记载该方案经复核被**否决**（Mihomo HTTP API 无 traffic-reset endpoint，凭空新增会把不存在的引擎能力写成第二真源）——照旧条目施工会推翻一条已裁决的架构结论；`SPACEUTIL-001` 同样已归档，条目验收却仍要求「`pill_tail` 腿通过」，而该判据 b146 已作废。
- `python3 scripts/parity/matrix_size.py`：一次「整批」该交多少帧只有一个真源——canonical 矩阵里非空场景行的条数，由 `matrix_scenario_count(surface)` 读出，`receipt-freshness-guard.py` 与 `slint-dock-material-guard.py` 都必须调用它，不得再手打常量；判定器也不得再用「历史批次声明过的最大数」反推门槛（一次残缺批次会永久抬高门槛）。空矩阵或缺表头是**报错**而不是返回 0——返回 0 会让所有批次「刚好达标」。新增消费者必须走同一入口，`capture-corpus-integrity-guard.py::matrix_size_findings()` 逐帧核对：脚本里出现硬编码矩阵规模、绕过共享源自行数行、或 surface→矩阵文件的映射与 `SURFACES` 不一致，都会咬。
- `MUSICFROG_NO_COMPILE_GATE=1 python3 scripts/quality/rustdoc-guard.py --mode docs`：no-compilation 工作流专用验证。离线 docs.rs 元数据/doctest 审计照跑，构建半按 `structure_gate_ownership.py` 的 typed 跳过码 `3` 显式退出，`cargo doc` 不被调用；env 未设时同一条腿仍对 7 个 neutral crate 全量 `cargo doc`。`ci-trigger-guard.py` 核对 `main-gate.yml` 中 env 只声明一次、值真、docs 腿仍注册、非注释行不出现 `cargo doc`；外部单测 `scripts/quality/tests/test_rustdoc_guard.py` 与 `test_ci_trigger_guard.py` 分别覆盖两棵树与 planted 缺陷。
- `python3 scripts/quality/structure_gate_ownership.py`：结构门只有三种结果——通过、红、跳过。跳过码 `3` 与「哪五条腿有权自称无事实可判」只在这一个模块定义；`check-structure.sh` 用 `--skip-code` 读协议，`structure-gate-guard.py` 用它核对跳过名单、必须写原因、且同一腿不能既跳过又被判红或登记为已知红腿。开发者树有 `.evidence/` 与编译产物，五条腿全部实判；无编译产物的 CI 树里它们逐条打印「skipped」原因并由采集器单列计数，绝不把量 0 帧的像素腿写成绿。`space_utilization.py --enforce` / `--check-export`、`receipt-freshness-guard.py --mode enforce`、`slint-dock-material-guard.py --mode enforce` 都从该模块取退出码，不留第二份数字；dock 守卫仍逐字检查 theme/contract/app_chrome 源码，只跳过其像素半。

- `python3 scripts/quality/ci-dependencies-guard.py --mode enforce`：`scripts/ci-python-requirements.txt` 是 CI Python 依赖的唯一真源。守卫从结构门所有 `gate` 腿出发，沿脚本之间的 import 闭包逐层扫描第三方模块（包括函数内懒加载与 `try/except ImportError` 包裹的 import），未登记的包会让该腿在 CI 里崩于 `ModuleNotFoundError` 之前，phantom 依赖也会被咬；凡是运行结构门的 workflow 必须用 `-r scripts/ci-python-requirements.txt` 安装，不得再手打包名。`--self-test` 10 项 planted 覆盖「漏登记 / 幻影依赖 / 漏写 import 名 / workflow 手打包名 / workflow 不装依赖 / 懒加载 / 守卫内 import / 仓库内模块传递依赖」。


每个守卫都支持 `--self-test` 自检，单元回归在 `scripts/quality/tests/` 下随结构门一起运行。

### 可选审计工具（非门禁）

覆盖率与变异测试是**补充证据**，不替代行为测试，也不进结构门；需要时本地手动跑：

- `cargo llvm-cov --workspace --summary-only`：覆盖率基线报告，用于发现完全没有被测到的路径；结论只作线索，缺口按行为补测试。
- `cargo mutants --package <crate>`：关键 crate 的变异测试，检查已有测试是否真的断言了行为；只在收口批次对少量 crate 抽样跑。

CI 对 macOS 和 iOS 目标暂时不编译、不打包；用户解除暂缓并更新平台矩阵/门禁之前，不得恢复 Apple matrix。

0.71 临时验收例外：只有向 dev 推送且改动 dev-acceptance.yml 本身时才启动。候选提交须通过产品版本与完整历史结构门。Windows 在一次性 runner 上分三组构建未签名 NSIS，核实安装、身份、文件哈希和卸载；Android 只验证 Gradle 弃用项、三种 Debug AAR 元数据与 JVM 宿主测试。只读仓库，无正式签名或发布，不代替真实设备验证。版本验收结束时一并移除临时入口和对应守卫特例。

独立试采 `dev-capture.yml` 也仅限 dev 推送改动其自身。仅使用仓库合成场景，顺序运行 Slint、Iced、Bevy。安装与构建后，在断网的私有虚拟桌面先试两个大窗口，失败则停止该表面，其他表面独立报告；通过后再按临时扩展矩阵核验实际 PNG 尺寸及空间判据。图像不上传，不改正式矩阵、语料和别名。此诊断不替代 SPACEUTIL-021 的正式整批重采、覆盖守卫和回执刷新。

普通 push、PR 和版本分支不会自动启动编译、模拟器或全量测试。只有 `v*` tag 会进入 `release.yml`，并通过 `workflow_call` 执行 workspace `cargo nextest` gate 后再构建发行产物。Android、Bevy、parity 和真机证据的高成本专用 workflow 只能手动从 `v*` tag 派发；分支引用会在 job 启动 runner 前被跳过。Android release workflow 自身会构建三个 flavor 的 APK；专用 Android gate 额外执行两 ABI Rust compile/Clippy、各 flavor JVM 与 Android Emulator 插桩测试、APK 身份检查和静态 manifest contract guard。插桩入口是 `bash scripts/android-emulator-tests.sh`：它使用 Gradle Managed Device 建立一次性 API 36 x86_64 AOSP 模拟器、离线运行来宾系统并保存测试结果；不得用普通 `connected*` 命令把这些用例发到真机。脚本对比运行前后的宿主接口地址和 IPv4/IPv6 路由摘要，发现变化即失败，不尝试修改或恢复宿主网络。ARM64 真机证据仍由 Android 阶段验收补齐。

## 交叉目标检查

普通本机构建使用 `cargo build`。桌面发布的两条 Linux 腿用 `cargo zigbuild` 指定 glibc 2.17 链接目标。Zig 也为本机的 Linux ARM64 交叉检查提供目标 C 编译器。

- 桌面交叉检查运行 `bash scripts/cross-check.sh`。Linux ARM64 腿通过 `cargo-zigbuild` 编译 `zstd-sys`、`ring` 等原生依赖，预检阶段允许 `openssl-sys` 解析宿主头文件。Windows ARM64 腿通过 `cargo-xwin` 与 Clang 使用 MSVC CRT/SDK，交叉检查用 `CARGO_FEATURE_NO_NEON=1` 规避 `blake3` 的交叉头文件问题。
- Android 交叉检查使用 NDK。先运行 `python3 scripts/android-toolchain.py check`，再运行 `bash scripts/android-check.sh`。

交叉检查为目标编译提供 L 级证据。Linux 发布验收需要对最终包内的 ELF 核对版本化的 glibc 符号，并在目标发行版运行安装和启动冒烟。APK 和设备行为各取独立回执。

## 最小可入库证据包

acceptance/certification 的小结论与逐帧摘要由 `scripts/parity/evidence_package.py` 打包；原始 PNG 仍留在 git-ignored 的 `.evidence/captures/` 与 `.evidence/corpora/`，**不入库**。一个包只放在 `.evidence/packages/<run-id>/`，由三个纯文本文件组成：

- `package.json`：run/commit/树指纹、捕获工具版本、生成时间与生成命令、被引用输入（registry、锚点表、三表面 corpus manifest）的 SHA-256，以及按表面汇总的 cells/pairs/ready/pending 结论。
- `frames.tsv`：每个 `(业务, 表面, 视口)` 的状态、帧路径与 SHA-256，**不存 PNG 字节**。
- `pairs.tsv`：每个 `(业务, 表面)` 的结论，连同 registry 自身引用的双视口摘要。

```bash
python3 scripts/parity/evidence_package.py --build --run .evidence/runs/<run-id> --out .evidence/packages/<run-id>
python3 scripts/parity/evidence_package.py --self-test
python3 scripts/parity/evidence_package.py --verify .evidence/packages --repo-root .
python3 scripts/parity/evidence_package.py --verify .evidence/packages --repo-root . --require-registry-coverage
```

verify 从 `frames.tsv` 重算结论，逐帧用本地像素与 tracked corpus manifest 复核摘要，并检查 registry ready/pending、被提交的输入 blob、时间戳与提交归属；缺帧、摘要不符、结论与表不一致、过期或在别的提交历史上打包都非零退出。日常结构门为证据全缺席保留了统一的 skip 码（既非通过也非失败），`parity.yml` 的发布批次在 acceptance 之后用 `--require-registry-coverage` 把「没有任何包」与「registry 的 ready 格没被任何包覆盖」都判红，因此发布链不会把不可复现的 59/59 写成绿色认证。`package.json` 绑定已提交输入：工作树中未提交的 manifest 编辑只打印 note，一旦提交就会改变摘要并被咬住；新版本发布前须在冻结树上重跑 acceptance，再用本次 run 打包入库。构建时还会拒绝逐帧摘要与已提交 corpus manifest 不一致的 run——当前 `b329-parity-iced-full2-closure` / `b329-parity-bevy-full-reclass` 就是这类旧树 run，必须先由冻结树复跑（`REL-0788`）产生新 run，才能入库。

## 普通测试隔离

workspace nextest 使用 mock、fixture 与 loopback；普通测试不得访问外网、启动真实 Mihomo、改宿主系统代理或启动宿主桌面。需要真实 Mihomo/sing-box 的 backend smoke 是有摘要锁定、显式运行的独立证据，不混进普通单元测试。UI parity 的 L1/L2/L3 行为证据由 [UI parity contract](crates/infiltrator-contract/docs/UI_PARITY_AUDIT.md) 和 `scripts/parity/` 管理，不由截图单独判定。

## 阶段门与通过标准

| 阶段门 | 自动化证据 | 平台/产物证据 | 关闭条件 |
| --- | --- | --- | --- |
| Core 契约切片 | focused nextest；迁移生产消费者后的 workspace nextest；格式、边界守卫；typed `Unsupported` 零副作用/读回回归 | Mihomo 锁定版本真实进程和 digest；后端切换需真实进程 conformance | 新契约覆盖全部生产消费者，同切片删除旧 API/DTO/wire/fallback/旧文案；引擎能力按真实版本登记。sing-box 未验收前明确 unsupported |
| Android owner / IPC | Rust owner request/reply/session/generation/readback 回归；三 flavor JVM suites；两 ABI 编译；链接边界/产品身份 guard | 最终 APK 的 `.so` / ELF 与进程归属；owner death/rebind、旧 reply、重启/adoption | 证明只有 `:vpn` 创建 Rust Core/config/VPN/引擎（Mihomo/sing-box） owner；Compose/Bevy/Slint 命令由同一 owner 受理并回读同一 snapshot；没有设备证据的行为保持 OPEN |
| Android VPN 生命周期 | typed state/transaction 回归；失败注入涵盖 builder、TUN、worker、FD、IPC deadline、取消、lease、撤权、队列饱和；无裸 `bool` 生命周期 API | 三 flavor 最新 APK；merged manifest instrumentation；系统授权拒绝/取消/成功；实际 VPN 流量及 stop/revoke | 配置冻结并绑定 generation/session；只有真实 TUN data-plane ready receipt 和 owner readback 后发布 Running；停止/撤权清理失败不伪报终态且可重试；进程与代理是独立状态轴 |
| Android 输入与 UI | Compose ViewModel/导航/滚动回归；Bevy TouchInput/Picking/gesture/ScrollPosition 回归；layout/token/resource guard | Compose、Bevy、Slint 各自最终 APK；同一设备上的点击、长列表、菜单、返回、Insets/IME；ARM64 真机视频和日志 | 单指点击/拖动/滚动不互相误触；50 项列表首尾可达；导航和弹窗有效；两种宽度/密度不溢出。缺设备时不标交互完成 |
| 产品候选 | 全量质量结构门、workspace nextest、三 flavor JVM/AndroidTest、APK identity/manifest | 安装/升级候选包，记录版本号、包名、显示名、图标、ABI、签名、APK SHA-256 和设备结果 | 版本只由登记的唯一源派生；所有 app 产品名/图标/launcher/artifact/签名规则一致；候选 APK 的证据绑定同一源码与产物 |

单元测试、编译、APK 组装、模拟器、真机是不同证据层。任何一层都不能替代表中其它层；截图证明视觉状态，不证明触控或业务操作成功。测试检查真实结果、错误恢复、取消副作用和身份边界；不以断言数量、实现字符串或测试发现本身证明行为。

## Android 验收场景

Compose 和 Bevy 用相同业务场景编号分别验收，但保留各自输入实现。Compose 核对 Material/Compose hit target、语义节点、滚动容器、导航、IME、系统返回和 Insets；只有 MotionEvent 入口证据异常时才下探原始 Android 输入。Bevy 依次记录 Android MotionEvent/winit、Bevy `TouchInput`、坐标/scale、Picking 命中与遮挡、Tap/Drag 仲裁、目标节点和 `ScrollPosition` 前后值；不能用 MouseWheel 代替触摸。Slint 使用 NativeActivity，须另行核验窗口生命周期、原生触摸和 shared-owner 请求/回读。

Compose 与 Bevy 都需覆盖：连续点击三个操作、按住与拖动、至少 50 项列表上下各 10 次滑动、点击行与滑动不误触、首尾边界、菜单开关、页面切换、系统返回、前后台恢复、窗口宽度/字体大小变化。固定栏与系统手势安全区应分别验证。应用控制另外覆盖清数据冷启动、Core-only start、StartProxy 授权拒绝/取消/允许、VPN 数据面 ready、StopProxy 保留 Core、PauseKernel 停止 Core、系统撤权、Service/owner 死亡和重绑。Slint 使用完整导入页面和同一个产品 owner；设备验收应按 [Slint 表面契约](crates/infiltrator-slint/docs/SURFACE.md) 覆盖桌面与 Android 响应式布局、实际可操作控件和 owner 回读。对共享 owner 明确不支持的导入入口，只核验其 typed unsupported 提示，不计为已实现业务操作。

## 证据记录

| 层 | 证据 | 不得外推到 |
| --- | --- | --- |
| L0–L2 | typed contract、单元/集成、mock、headless 行为、静态 guard | Android 系统资源、真实内核、设备输入 |
| L3 | 锁定 core、资产摘要、API/schema 及真实后端操作 | 其它版本、其它平台或 Android VPN |
| L4 | Android APK、合并 manifest、模拟器/目标设备行为 | 未测试的 flavor、ABI、设备、系统版本 |
| L5 | ARM64 真机授权、VPN 流量、IME、后台/网络/功耗 | 其它设备型号和环境 |

每条设备记录至少包括源码 commit/dirty 状态、产品 flavor、版本、application ID、APK SHA-256、ABI、Android/API、设备型号、屏幕 dp 与物理尺寸、density/fontScale、测试步骤、预期/实际结果和原始 logcat/操作视频路径。只在设备可用时标记已验证；未执行的步骤写为 `OPEN` 或 `INCOMPLETE`，不得使用“推断通过”。

阶段内按边界写代码和 focused tests；跨 crate/跨进程切片合拢后再运行一次统一验证。Compose、Bevy 与 Slint 的 JVM、APK 和 AndroidTest 在同一 Gradle invocation 生成，避免共享 Rust/JNI 增量产物发生并发冲突。格式、`git diff --check`、静态门和 nextest 仍按各自入口单独报告。Android emulator/ARM64 设备验收与高成本 APK 构建集中在阶段门，不为每个组件重复打包。
