# 多端验收工具

> 层级：L3

本目录只实现多端验收注册表、nextest 锚点、构建身份和像素回执的解析与执行。0.80 只登记 NSH 与 Slint，共享 `infiltrator-contract::parity` 业务目录。结构门通过只说明声明齐全，不说明功能、像素或平台验收通过。

```bash
# 只检查声明结构
python3 scripts/parity/resolve_surface_evidence.py --structure-only

# 编译注册表并发现实际测试
python3 scripts/parity/resolve_surface_evidence.py --report-json target/parity/evidence.json

# 验收一个业务（单表面）
bash scripts/parity/accept-surface-interactions.sh 'connections-grouping' --surfaces slint

# 批量验收：多个业务、两个表面、失败不中断
bash scripts/parity/accept-surface-interactions.sh 'connections-grouping,logs-scroll-lock' --surfaces nsh,slint

# 批量验收：注册表里的全部业务
bash scripts/parity/accept-surface-interactions.sh --all
```

取证产物与验收记录写入 `.evidence/`。交互截图使用隔离的虚拟合成器；Pillow 用于像素几何分析。普通测试入口不会把 pending 或静态页面截图解释为平权通过。

## 批量验收的判定口径

一次验收对每个 `(业务, 表面, 视口)` 单元格给出 `certified` / `uncertified` 与原因，机器可读结果写在
`.evidence/runs/<stamp>/certification.json`（逐格）与 `certification.tsv`（逐格表格）。一个业务失败不会中断整批；
批次结束时只要还有一个被承载的单元格未认证，整批仍然失败。

每个单元格要同时满足三件事：

1. **L1/L2 行为锚点**：注册表里该业务的 contract 与 scenario 锚点存在、可发现且测试通过。缺失或失败会写明
   缺哪一层、哪个测试。
2. **L3 真实像素**：私有合成器栈里真实截图，进程 PID、窗口 ID、PNG 摘要、构建清单摘要、原生 bounds 全部绑定；
   NSH 还要通过原生渲染帧比对（`rendered_frame.py`）。
3. **L3 交互真实性**：表面必须真的激活了该业务。判据是黑盒像素差：同一页面同一视口的「未激活基线」截图与
   「已激活」截图在交互 region 内必须有可测差异；两次基线截图之间的差异是噪声地板，交互差异必须压过噪声地板。
   只挂载路由、只回退到页面级观察的表面会被判为 `no demo interaction`，不会因为写了 `activated=true` 就蒙混过关。

## 表面与载体

- `feature_evidence.tsv` 有 60 × 2 × 2 = 240 格，`cross_surface_manifest.tsv` 有 120 格。每个业务分别登记共享契约和当前产品自己的场景测试。动态发现只编译所选产品及锚点所属的包。忽略、未发现或其他表面的同名测试均不算通过。
- `FeatureSpec::nsh_page` 与 `slint_page` 是捕获目标，不是已实现的声明。空值不得引用场景测试。`shell-keyboard-focus` 属于窗口外壳，无独立业务页，两格均保持 `pending`，不伪造像素。其余 59 个业务分别要求标准与紧凑视口，合计 236 张业务帧。
- `generate_unified_matrix.py --check` 检查两份计划。NSH 的 `capture_nsh_scenarios.tsv` 是规范矩阵；`scripts/capture-nsh-matrix.sh` 以 `capture-tools` 构建真实产品二进制，在隔离的 KWin 虚拟宿主 + 嵌套 niri 中逐行打开真实 `App`，驱动页面自己的 GTK 控件并把原生渲染器读回（`rendered-frame.png`）先于 `CAPTURE_READY` 落盘。`Outcome::Changed { anchor }` 只比较 anchor 结果区域内的真实像素（connections 的 `connections-rows`、proxies 的 `proxies-rows`、logs 的 `log-viewport`、rules 的 `rules-viewport`），输入框文字或光标变化不能单独满足交互。捕获驱动有显式等待/结算 deadline；超时或渲染失败时原子写 `CAPTURE_FAILED <reason>` 而不写 `CAPTURE_READY`，脚本提前识别失败并在 `failed-marker` 诊断中保留原因（APP 环境启用 `RUST_LOG=info`）。`CaptureHost` 是只读的确定性 live fixture owner：仅应答 `ApplyOutboundUiPreference(SetSearchQuery)` 的 typed 读回并拒绝其余 intent（`Unsupported`）。尚未实现的业务场景只发布 `activated=false`（捕获记为 `failed-marker`），不伪造交互，不能借用 Slint 截图或把无头测试视为像素回执。
- `--surfaces slint` 等单表面验收只判决选中的产品；另一表面仍是独立缺口。全量 `visual_receipts.py` 使用 `--nsh-run` 和 `--slint-run`，核验各自进程、窗口及构建身份。
- 0.71 的未分版本语料、旧图别名和空间债务仅供归档审计。0.80 的索引使用 `.evidence/corpora/0.80/<surface>/manifest.tsv`。产品构建身份绑定版本线，旧包、旧的选择记录、旧回执均不能转成 0.80 认证。`space_utilization.py --current --surface <surface> --run <run> --enforce` 从零例外开始；NSH 缺少导出的主内容规则时不会假报通过。
- `cross_surface_manifest.tsv` 的 `ready` 行由 `export_manifest_references.py` 从 tracked corpus `manifest.tsv` 重导出：
  standard 与 compact 两行必须同时存在且 `status=ok`，理由只引用两条全长度 SHA-256；任一行缺失或非 `ok` 即降为 `implemented`。
  结构门用 `parity-reference-guard.py` 复核每条引用。这些引用证明索引行可查，不证明 PNG 字节已在本地存在，也不替代
  `visual_receipts.py` 的真实像素验收。

## 原生启动窗口与视觉回归 smoke（不计入验收）

入口 capture_native_smoke.py 从当前 NSH、Slint 实际桌面产品二进制打开正常窗口，而非 demo、headless harness 或重画截图。
它捕获默认概览的 1180×780 和 720×480 共四张 PNG，验证原生窗口的进程身份、可执行文件、绘满后的尺寸和深色像素，
记录截图 SHA-256、字体摘要、配置、显示栈和 Git SHA。它不会写入业务证据索引、提升 ready 或代替交互验收。

在 Linux 专用、已启用 lo 的仅回环网络命名空间运行（不要改宿主接口）。依赖 Xvfb（systemd socket activation）、
xauth、xdotool、xprop、xwininfo、ImageMagick import、fontconfig、Pillow、C 编译器和 libseccomp。
脚本不连接现有桌面会话、D-Bus 或用户配置。产品只继承预连的认证回环 X11 通道；启动前实测内核过滤会阻断
新 connect、accept、UDP/raw 与 io_uring，而产品可用性探测仅可短暂尝试 TCP bind/listen。

    python3 scripts/parity/capture_native_smoke.py --sha "$(git rev-parse HEAD)" --out target/native-ui-smoke

既有二进制只做 smoke，不能证明构建来源。冻结后用 product_build.py 归档，传两份 manifest 以核对 Cargo 输入和二进制：

    python3 scripts/parity/capture_native_smoke.py --sha "$FROZEN_SHA" --nsh-build "$NSH_BUILD_MANIFEST" --slint-build "$SLINT_BUILD_MANIFEST" --out target/native-ui-smoke-candidate

如需回归比较，追加 --baseline target/native-ui-smoke/receipt.json。比较同一表面、同一尺寸的像素差异，
要求两包配置和显示栈相同且基准图摘要匹配。默认任何变化都不通过；可用 --max-changed-fraction 显式设置比例阈值。
输出保留原图和差异比例，非产品认证结论。

## Linux 原生输入 smoke（独立于认证）

`native_interaction_smoke.py` 使用同一私有 Xvfb 与内核网络封锁，以 XTEST 鼠标和键盘操作两个产品的真实窗口。
它向新建的私有目录写入 Juniper、Redwood 两个无节点配置；核对可见的配置列表、搜索读回、清除按钮后的键盘焦点及导入表单的可读提示、键盘切换和取消，
紧凑视口另核对已打开页面在 1180×780 改为 720×480 后仍显示，必要时以真实滚轮分别核对两行。入口定位或观察缺失记为 `not-observed` 并非零退出，
不把 OCR 无法识别当作已证实的产品缺陷。每次使用新配置，不保留截图、不补画、不触发 VPN、代理或更新。
依赖见上文，另需 Tesseract 的英文识别数据；内核文件需事先按 `packaging/mihomo-assets.json` 准备。
脚本不会下载，在产品私有目录安装的调用门只允许 `mihomo -v`，任何启动或测试内核参数被拒绝。

    python3 -B scripts/parity/native_interaction_smoke.py --sha "$FROZEN_SHA" --checkout "$CLEAN_CHECKOUT" --mihomo "$VERIFIED_MIHOMO" --nsh-binary "$NSH_BINARY" --slint-binary "$SLINT_BINARY" --out target/native-interaction-smoke

默认运行两产品；`--surface nsh` 或 `--surface slint` 明确缩小范围。推荐用 `--nsh-build`、`--slint-build` 提供产品归档
以核对 Cargo 输入；裸二进制只记录字节摘要。输出 `interactions.json` 是本次观察，不利于 OCR 的环境可重跑，不是认证回执。

### 单跑 NSH 导入表单

`--scenario nsh-import` 只打开 NSH，分别在 1180×780 和 720×480 跑同一流程。先打开配置页；紧凑轮在缩窗后才点击导入。
按实际可见标签定位名称和订阅 URL 输入框，各自裁读提示与键入的合成文本。真 Tab、Shift+Tab 后分别确认输入进入新的框、原框内容不变；
只点击 **Cancel**，不按提交、不输入实际订阅链接。取消后同时核对私有夹具的配置文件摘要与既有活动选择，缺少选择记录也不算通过。
`--observe-timeout` 可以为慢环境调整读回等待和单次捕获/OCR 子进程的时限（默认 7 秒，最大 60 秒），不需要替换两套坐标。

    python3 -B scripts/parity/native_interaction_smoke.py --scenario nsh-import --sha "$FROZEN_SHA" --checkout "$CLEAN_CHECKOUT" --mihomo "$VERIFIED_MIHOMO" --nsh-build "$NSH_BUILD_MANIFEST" --observe-timeout 12 --out target/native-nsh-import

也可以传 `--nsh-binary "$NSH_BINARY"`（只记录二进制摘要）。两轮均须观察到名称/URL、正反向键盘焦点与无写入的取消；
回执中的 `import_cancel_readback` 保存取消前后摘要，不保存截图、活动选择内容或配置文本。它不验证提交、订阅下载或多端认证。

### 单跑 Slint 命令面板快捷键

`--scenario slint-palette-shortcut` 分别在 1180×780 和 720×480 使用真实桌面 Slint。点击标题栏不触发动作的 “Lumen” 标记后，
先以实绘的 Overview / Dashboard、概览正文与已加载的合成配置排除尚未准备好的画面，再仅用 Ctrl+K 打开预览；分别识别面板输入提示和实际面板标题，并在无点击或 Tab 的情况下键入合成字串、读回原输入。
再通过规则侧栏打开规则页（紧凑轮先开规则再缩窗，需观察到新的紧凑布局而非旧画面），在真实搜索框里键入、按 Ctrl+K 核对界面与字串不变、
直接续字核对焦点没有被抢。全程不确认任何预览、不刷新规则、不启动内核，检查私有夹具配置文件和当前选择未改变。

    python3 -B scripts/parity/native_interaction_smoke.py --scenario slint-palette-shortcut --sha "$FROZEN_SHA" --checkout "$CLEAN_CHECKOUT" --mihomo "$VERIFIED_MIHOMO" --slint-build "$SLINT_BUILD_MANIFEST" --observe-timeout 12 --out target/native-slint-palette-shortcut

也可用 `--slint-binary "$SLINT_BINARY"` 记录二进制摘要；看不见标题、输入、预览或读回时在 `interactions.json` 记为未观察。
这是正常产品原生输入的验证入口，不把 Python 测试输入模拟或无头 WindowEvent 当成实窗，也不证明真实规则或命令执行。

### 规则搜索：原生 GTK 测试夹具

常规产品窗口若未运行内核，不能用空的规则页证明实际筛选。以下仅编译开发测试 example：它以固定英文合成 owner 给真实 NSH `App` 发布三条已加载规则，
不打开实际产品会话、不跑内核，拒绝并记录所有 owner 写入尝试。测试驱动仍使用上面的私有认证 Xvfb、只回环、seccomp 与 `mihomo -v` 门。
在 1180×780 和 720×480 实际观察原三行、真实键入后只剩原第三行、无匹配提示、以及点 **Clear** 后恢复原顺序。

    cargo build --locked --offline -p infiltrator-nsh --example native_rules_search_fixture
    FIXTURE="${CARGO_TARGET_DIR:-target}/debug/examples/native_rules_search_fixture"
    python3 -B scripts/parity/native_rules_search_smoke.py --sha "$(git rev-parse HEAD)" --checkout . --fixture-binary "$FIXTURE" --fixture-sha256 "$(sha256sum "$FIXTURE" | cut -d' ' -f1)" --mihomo "$VERIFIED_MIHOMO" --out target/native-rules-search

`native-rules-search.json` 只记录 `test-only-native-synthetic-rules-search`，包含实际读取次数和被拒写次数（通过必须为零）；不保存截图。
它不是正常产品 owner、真实运行规则、匹配高亮或多端认证的证据，也不替代 Headless 行为回归。不能用正式产品 binary 作为该夹具。

要额外验证原生匹配高亮，在同一命令加 `--check-highlight` 并指定新输出目录；仍用原 example。
在无查询的第三行识别原句与 `fixture` 的实际字符位置；真键入混合大小写查询后，按同一行左右未命中的字重新定位，
核对底色只覆盖匹配片段、原字形上的实际墨色与底色对比至少 4.5:1。真实 **Clear** 后需恢复三行与匹配片段原来的像素。
局部位置、颜色、字形读回无法成立时单列 `not-observed` 并非零退出，不把全行像素差、OCR 超时或已过滤结果作为高亮证明。
独立输出 `native-rules-highlight.json`；不覆盖普通搜索回执，不保存原图、不证明 Unicode/多处匹配的像素（其范围另有无头回归）。

## 本目录的组成

| 文件 | 职责 |
|------|------|
| `accept_surface_interactions.py` | 批量验收：行为锚点 + 捕获矩阵 + 逐格报告 + 注册表收口 |
| `interaction_delta.py` | 交互真实性判据：已激活截图与未激活基线的像素差与噪声地板 |
| `visual_receipts.py` | 进程绑定的像素回执构建与校验（严格与批量两种模式） |
| `resolve_surface_evidence.py` | 注册表 × 真实 discovery × 像素回执的收口解析 |
| `manifest_references.py` | `ready` 行的双视口 corpus 引用格式与唯一 manifest 读取器 |
| `export_manifest_references.py` | 从 tracked corpus manifest 确定性重导出 `ready` 引用；证明不全时降级 |
| `product_build.py` | 不可变产品构建身份（构建清单、build id、输入指纹） |
| `evidence_progress.py` | 历史已验收基线与本批次候选的分开统计 |
| `evidence_package.py` | 把一次 acceptance 收敛成可入库、可 diff、可复算的最小证据包；只存结论与帧摘要，不存 PNG |

`resolve_surface_evidence.py` 的 `--require-surfaces` / `--accepted-surfaces` 限定一次验收覆盖哪些表面：没有
scenario 锚点的表面不能被算作「已关闭」，只能作为 `not_certifiable` 记录在验收报告里。

## 最小证据包

一次全量验收的 JSON 与 PNG 都在 `.evidence/` 里；只有三个文本文件进入版本控制：

```bash
python3 scripts/parity/evidence_package.py --build --run .evidence/runs/<run-id> --out .evidence/packages/<run-id>
python3 scripts/parity/evidence_package.py --self-test
python3 scripts/parity/evidence_package.py --verify .evidence/packages --repo-root .
python3 scripts/parity/evidence_package.py --verify .evidence/packages --repo-root . --require-registry-coverage
```

- `package.json`：commit/树指纹、捕获命令与工具版本、生成时间、被引用 tracked 输入的 SHA-256、按表面的 cells/pairs/ready/pending 结论；`frames.tsv` 是逐格状态 + 帧路径 + SHA-256；`pairs.tsv` 是逐业务/表面结论 + registry 自身引用的双视口摘要。
- 校验从帧表重算结论，逐帧复核摘要：开发树上有 PNG 就复算字节，CI 树上没有 PNG 就读 tracked corpus manifest。缺帧、摘要不符、结论与表不一致、registry 冲突、tracked 输入变动、过期或新提交历史都会非零退出；目录中只含旧版归档或完全缺少当前版本包时，日常结构门按 skip 协议退出，绝不当作绿色认证；发布批次的 `--require-registry-coverage` 把缺席和 registry ready 未覆盖都判红。
- 输入摘要与结论绑定**已提交字节**；工作树里未提交的 manifest 编辑只打印 note，一旦提交就会改变摘要并被咬住。构建时会拒绝逐帧摘要与已提交 corpus manifest 不一致的旧 run。`.gitignore` 只放行这三个文件名；包目录里出现的 PNG、日志或草稿继续被忽略。原始捕获和发布语料仍然不入库。

### NSH 原生窗口中的本地页面导航

沿用上面的只读 Rules 夹具和原生隔离，不用真实 owner 或运行真实内核。单独运行此入口，不改变 Rules、高亮、导入或 Slint 的回执。两个真实窗口各从冷 Ctrl+K 开始，实际打字过滤并用 Tab+Return 打开 Logs；Alt+Left 回 Overview 和原触发按钮，再以指针打开 Rules。Rules 搜索必须保留同一输入、可直接续字且实际只留下合成 Willow 规则；每轮独立读 owner 账本，写入尝试必须为零。

    python3 -B scripts/parity/native_nsh_navigation_smoke.py --sha "$ELF_SOURCE_SHA" --checkout "$ELF_SOURCE_TREE" --fixture-binary "$FIXTURE" --fixture-sha256 "$(sha256sum "$FIXTURE" | cut -d' ' -f1)" --mihomo "$VERIFIED_MIHOMO" --out "$PRIVATE_NAVIGATION_RECEIPT"

`native-nsh-navigation.json` 记录同一次回放的 1180×780、720×480、源树/ELF/驱动摘要与实际检查。单独输入带和规则行裁区可区分实际录入、文字回显和真实结果；不保存截图。不代替真实账户、实际 Core、系统输入法、全平台或 UI 等价验收。

### NSH 连接搜索高亮：原生 GTK 测试夹具

复跑只用三条合成连接的只读 owner、私有认证 Xvfb/XTEST、仅 `lo` 和上面的网络封锁，锁定的 Mihomo 仅允许 `-v`。不启动真实 Core。
按匹配片段测到的 6.306:1 是**连接行里的端点字**，不涵盖搜索输入框。原回执两种尺寸各 7/7、59/46 次读和零次写入，
验证排除错主机/端口、只命中隐藏字段时不回显或标记它、清除后恢复。没有真实连接、操作系统输入法或多端认证。

在仓库根目录把 `EVIDENCE_REF` 设为含本节和三件工具的已入库提交，`PRIVATE_WORKSPACE` 设为仓库外的新私有绝对目录，
`VERIFIED_MIHOMO` 为事先按本节来源锁核对的本地二进制绝对路径。只将夹具放入构建树；驱动及依赖从原版本独立导出，不污染构建树。

```bash
(
  set -euo pipefail
  base=4fac707c7692eb41d0630c465bd4996992c25a9d
  name=native_connections_highlight_fixture
  example="crates/infiltrator-nsh/examples/$name.rs"
  driver=scripts/parity/native_nsh_connections_highlight_smoke.py
  checkout="$PRIVATE_WORKSPACE/source"
  tools="$PRIVATE_WORKSPACE/driver"
  mkdir -p "$tools" "$PRIVATE_WORKSPACE/bin"
  git worktree add --detach "$checkout" "$base"
  git show "$EVIDENCE_REF:$example" > "$checkout/$example"
  git -C "$checkout" add -- "$example"
  test "$(git -C "$checkout" write-tree)" = 7bf4d8c3836e5f388c506fab85edb43e544c37fc
  git -C "$checkout" commit -m 'Local-only NSH native Connections fixture'
  git archive "$base" scripts/parity | tar -x -C "$tools"
  git show "$EVIDENCE_REF:$driver" > "$tools/$driver"
  printf '%s  %s\n' 0c22364d613b049331edcf8fab98867a3fb7f3db6b15deca64cfcfeb2cfd11de "$tools/$driver" | sha256sum -c
  (cd "$checkout"; CARGO_TARGET_DIR="$PRIVATE_WORKSPACE/target" cargo build --locked --offline -p infiltrator-nsh --example native_connections_highlight_fixture)
  fixture="$PRIVATE_WORKSPACE/bin/$name"
  install -m 0555 "$PRIVATE_WORKSPACE/target/debug/examples/$name" "$fixture"
  python3 -B "$tools/$driver" --sha "$(git -C "$checkout" rev-parse HEAD)" --checkout "$checkout" \
    --fixture-binary "$fixture" --fixture-sha256 "$(sha256sum "$fixture" | cut -d' ' -f1)" \
    --mihomo "$VERIFIED_MIHOMO" --out "$PRIVATE_WORKSPACE/receipt"
)
```

使用默认桌面特性。入库的原始回执 `docs/evidence/nsh-connections-native-080.json` 绑定本地提交 `017ec336ff3f0e5719a5e1572875a4f925ab09f9`，
原 ELF SHA-256 为 `aacadf64ccbbdadb2e787294eda5de666788de4a5469aa52912fb49e0d6da750`。
复跑只要求同上面的源树与工具字节；新本地提交和 ELF 摘要可以不同，必须记录新一次的实际值，不覆盖历史回执。

### NSH 连接搜索输入：暗色实窗可读性

继续使用上节独立的 source/driver 两棵树、认证私有 Xvfb 与锁定只允许版本查询的 Mihomo。为重建此次对照，在只读示例复制后、源树记录前，再从含本节的实际入库 `READABILITY_REF` 叠入三个生产文件（不复制测试或其它改动），用下面的树摘要替换上节的检查：

```bash
for file in crates/infiltrator-nsh/src/pages/connections.rs \
    crates/infiltrator-shared/src/locales_table_workflow_en.rs \
    crates/infiltrator-shared/src/locales_table_workflow_zh.rs; do
  git show "$READABILITY_REF:$file" > "$checkout/$file"
  git -C "$checkout" add -- "$file"
done
git -C "$checkout" add -- "$example"
test "$(git -C "$checkout" write-tree)" = 6b18cfea734f2aa2087f7afe7de9742645fc44a6
```

然后按上节创建本地固定提交，离线构建相同示例，并保留已按摘要导出的高亮驱动及辅助工具。这次不运行上节的高亮回放，改为：

```bash
probe=scripts/parity/probe_nsh_connections_search_paint.py
git show "$READABILITY_REF:$probe" > "$tools/$probe"
printf '%s  %s\n' 8fb14f63e02c29b6485ac771567a6133fdc708f6785acaa74a1d34a5c45ccf44 "$tools/$probe" | sha256sum -c
python3 -B "$tools/$probe" --helpers "$tools/scripts/parity" \
  --sha "$(git -C "$checkout" rev-parse HEAD)" --checkout "$checkout" \
  --fixture "$fixture" --fixture-sha256 "$(sha256sum "$fixture" | cut -d' ' -f1)" \
  --mihomo "$VERIFIED_MIHOMO" --out "$PRIVATE_WORKSPACE/receipt-search-input"
```

只读合成暗色 GTK 中测实际占位、输入字与键盘焦点边线；不保存截图、不会断开连接，也不认证系统输入法或浅色原生外观。原回执是 `docs/evidence/nsh-connections-search-paint-080.json`，不同于上节的标题着色。每次新复跑记录自己的真实源码/工具/ELF 摘要，不覆盖原件。

### NSH 代理搜索的原生 GTK 可读性与本地筛选

这是手工 Linux 验证，不参与认证、CI 或发布。使用独立的合成三节点 GTK example、只含回环网卡且无对外路由的环境、私有认证 Xvfb/XTEST，以及上述已锁定的 Mihomo（只允许其执行 `-v`）。不要把正式产品二进制或真实用户配置交给该入口。输出目录必须是新的私有路径；真实画面留在那里，不加入仓库。

```sh
# 在干净检出根目录，启用 NSH 的默认 desktop-backend：
export CARGO_TARGET_DIR="$PRIVATE_BUILD_TARGET"
CARGO_NET_OFFLINE=true CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo build --locked --offline --jobs 1 -p infiltrator-nsh --example native_proxies_keyboard_fixture
fixture="$PRIVATE_BIN/native_proxies_keyboard_fixture"
install -m 0555 "$CARGO_TARGET_DIR/debug/examples/native_proxies_keyboard_fixture" "$fixture"
python3 -B scripts/parity/probe_nsh_proxies_search_paint.py \
  --sha "$(git rev-parse HEAD)" --checkout "$PWD" \
  --fixture-binary "$fixture" --fixture-sha256 "$(sha256sum "$fixture" | cut -d' ' -f1)" \
  --mihomo "$VERIFIED_MIHOMO" --viewport both --out "$PRIVATE_NEW_PAINT_RECEIPT"
```

两个窗口各核对未聚焦的占位文字、Tab/Shift+Tab 走出的焦点轮廓，以及实际输入后仅余匹配合成行。保留对比度、裁区、原帧哈希和合成 owner 的读写账本。达不到阈值、定位不确定或有命令进入账本，都不算通过。这仅验证 Linux GTK 暗色搜索与这条本地查找，未使用真实 Core、流量、VPN、系统输入法或其它平台；不证明后续选择、收藏或详情动作。[固定原生收据](../../docs/evidence/nsh-proxies-search-paint-080.json)记录已观察的双尺寸和哈希。

如需另验选择、收藏和详情，用同一份合成 example、原封锁、同样的 `--sha`、`--checkout`、ELF 和锁定资产参数，改调用 `scripts/parity/native_nsh_proxies_keyboard_smoke.py`，并用独立新输出目录。它只允许三条预声明的合成动作，结果须逐步观察，不将只见菜单、命令已发或键盘输入视作当前操作完成。[1180×780 标准收据](../../docs/evidence/nsh-proxies-keyboard-native-standard-080.json)和[720×480 紧凑部分收据](../../docs/evidence/nsh-proxies-keyboard-native-compact-080.json)是分别运行：标准观察 8/8，紧凑只观察 6/8，详情未算通过。两份均不录入正式认证。

**代理详情首行与键盘焦点（0.80）**。历史紧凑 6/8 未观察到打开后的第一条事实，故旧工具没有按第二次 Enter，不能据此认定关闭失败。改前的额外诊断在唯一一次 Page Down 后看到了该行的 Protocol 和值，再按 Enter 也能关闭；这不算自动展示通过。[同一正式判据的旧红](../../docs/evidence/nsh-proxies-disclosure-compact-before-080.json)与[双尺寸正式回执](../../docs/evidence/nsh-proxies-disclosure-native-080.json)都不加这个滚动步骤。

复跑使用本节原有的干净 fixture 构建、私有认证 Xvfb、仅回环网络及 `-v` 内核门。新建输出目录，逐项读回：

```sh
python3 -B scripts/parity/native_nsh_proxies_keyboard_smoke.py --viewport both \
  --sha "$(git rev-parse HEAD)" --checkout "$PWD" --fixture-binary "$fixture" \
  --fixture-sha256 "$(sha256sum "$fixture" | cut -d' ' -f1)" \
  --mihomo "$VERIFIED_MIHOMO" --observe-timeout 10 --out "$PRIVATE_NEW_KEY_RECEIPT"
cargo nextest run --locked --offline --build-jobs 1 --test-threads 1 \
  -p infiltrator-nsh --lib -E 'test(disclosure_tests::)'
```

真窗源快照 `8279303ee416fc691a56e79d453641643823ef3c`/tree `9c19031366591da3e772bb2e3cce94ac8c0e651e`：720×480 和 1180×780 均为 8/8。紧凑窗 Birch、Protocol、真实值 “Not observed” 的纵坐标是 404/443/467；标准窗是 463/502/526。两窗都没补滚动、点击或 Tab，第二次 Enter 即收起；每窗恰有三笔合成选择/收藏写入。固定 ELF SHA-256 `f1d022c45750395ba9811e502eaed12747cb0a8646b33aa9ae125d3492cae736`，公开 `cd30f435` 的 5 份相关 Rust 源与测试、示例、检测器、原始 JSON 共 8 个 Git blob 与实测副本一致。这不是对公开累计整树或其它平台的实测声明。库测试 run `028c5a0d-6fee-4ae2-ad3d-c6dddf158af8`：目标 2/2，147 项未运行。覆盖同成员跨两组的精确归属、12 项事实、一次性滚动，以及再次关闭；不是双组真窗认证。

### 复跑紧凑窗的过滤与键盘焦点恢复

这是已归档的窄场景，不替换常规键盘矩阵。在已密封的 Linux 验证机上，继续使用上节的合成 fixture、锁定的 Mihomo（只用于 `-v`）、私有认证 Xvfb、仅回环且禁止外部连接的环境。创建全新私有工具目录，取出测量时的公开工具基线，应用很小的覆盖补丁，而非拿以后可能变化的脚本充作原测量：

```sh
tools_root="$(mktemp -d)"
git archive cd30f43599938eb0e07d5afe6655c5cff30fdcac scripts/parity | tar -x -C "$tools_root"
tools="$tools_root/scripts/parity"
cp "$tools/native_nsh_proxies_keyboard_smoke.py" "$tools/filter_focus_smoke.py"
patch_file="$PWD/scripts/parity/receipt-patches/nsh-proxies-filter-restore-080.diff"
(cd "$tools" && patch --batch -p1 < "$patch_file" &&
  echo 'b580cfce8eda8df0f9bf9cd77e92dc511a215eacde3aa12687d7cfd64a46041f  filter_focus_smoke.py' | sha256sum -c)
python3 -B "$tools/filter_focus_smoke.py" --sha "$(git rev-parse HEAD)" --checkout "$PWD" \
  --fixture-binary "$fixture" --fixture-sha256 "$(sha256sum "$fixture" | cut -d' ' -f1)" \
  --mihomo "$VERIFIED_MIHOMO" --viewport compact --observe-timeout 10 --out "$PRIVATE_NEW_FILTER_RECEIPT"
```

[原始 720×480 回执](../../docs/evidence/nsh-proxies-filter-restore-compact-080.json)的 12/12 都有实际 GTK/XTEST 读回：输入框中两次分别输入 `fixturex`、`fixturez`，看到空状态后退格恢复 `fixture` 和两行结果。经历过滤的键盘操作未增加三条既定合成命令之外的 owner 写入。固定 fixture 源 `8279303e`，ELF SHA-256 `f1d022c45750395ba9811e502eaed12747cb0a8646b33aa9ae125d3492cae736`；无真实节点、用户资料或其它平台认证。相邻挂载键盘用例 `proxies_keyboard_readback` 另计 6/6。
