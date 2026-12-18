# infiltrator-cli

> 层级：L3

命令行入口：解析参数、选择输出方式并调用共享 application/core 能力。

命令行为和错误语义复用 contract。Outbound 命令为本次 invocation 建立本地 `CoreApplication` owner session，并将当前运行进程接入该 session；CLI 不复制 outbound 业务规则。

## 只读配置查询

三种内核使用相同配置名时的[真实 CLI 对照、校验范围与复跑指令](../../docs/CLI_NATIVE_PROFILE_READER_080.md)。

`profile list`、`profile show [名称]`、`profile current` 按持久化的活动内核读取。Mihomo 与 Concord 使用各自的 YAML 命名空间，sing-box 使用独立的 JSON 命名空间；同名文件不互相替代。没有选择时，仍可列出或按名称查看 Mihomo 配置，但 `current` 和省略名称的 `show` 不会猜测当前文件。未登记的内核会明确报错。此约定不改变 `profile use` 切回 Mihomo 或 `profile concord` 显式选用 Concord 的写入语义。

## Outbound 命令

`outbound list` 显示当前 Core 的 typed inventory、opaque ID 与已观察到的当前选择；`outbound select <collection-id> <outbound-id>` 和 `outbound probe <outbound-id>` 使用该 inventory revision 创建 contract request。选择操作要求 membership 校验与写后读回；探测结果保留 `Measured`、`TimedOut`、`Unsupported`、`Failed` 状态。

每次 outbound 命令都通过 `ProcessCoreController` 和 `ControllerReadiness` 确认正在运行的 Core，再由本次 CLI invocation 的唯一 `CoreApplication` owner 生成 scope。各引擎适配器（Mihomo / sing-box adapter）从同一 owner 读取 scope，并为 inventory observation 产生 revision；CLI capability gate 只开放有精确版本证据的操作。没有可采用的运行中 Core 或版本证据时，命令 fail closed。

## 终端能力协商

CLI 在启动期协商终端能力，即在进入任何交互循环之前确定渲染层该用多少颜色、该走哪条图形协议：

- 色彩深度是 typed 档位：`truecolor` / `ansi256` / `ansi16`；上限由终端自报的能力决定，`NO_COLOR` 与 `FORCE_COLOR` 是使用者的显式约束。
- 图形协议是 typed 档位：`kitty` / `sixel` / `none`。
- 协商只读终端自报的环境信号（`TERM`、`COLORTERM`、`TERM_PROGRAM`、`KITTY_WINDOW_ID`、`XTERM_VERSION`、`WT_SESSION`），全程不读终端输入，因此既不会抢占按键，也不会因为等待终端应答而卡死。

`infiltrator terminal capabilities` 打印协商到的能力，`--json` 给出结构化视图；`infiltrator terminal quantize <rrggbb>` 把一段真彩折算到三档色彩，用来核对主题色在受限终端上的表现。

## 只读检查活动内核

[真实 CLI 的红绿对照、跳过与失败的区别、复跑命令](../../docs/CLI_SELECTED_ENGINE_DOCTOR_080.md)。

`infiltrator doctor run --only version.binary_available --json` 检查活动引擎，不会调用内核程序。已选 Mihomo 或从未选择内核时沿用本地 Mihomo 检查；已选 Concord 时核对锁定的本地资产。如果持久的活动引用损坏，结果为 `fail`（退出 1），而不是猜测 Mihomo。所选引擎若未接入本宿主的只读检查（目前包括 sing-box），结果为 `skip`，不据此断言已安装、缺失或建议重装。只有 `pass` 表示该检查通过；按既有 doctor 约定，仅有 `skip` 而没有 `fail` 的报告同样退出 0。可用 `doctor explain version.binary_available` 查看范围。

## Concord 原生 Rust 内核（桌面，与 Mihomo / sing-box 同级）

Concord 是独立的受管进程，不是替换 Mihomo 的同名文件，也不要求转换已有配置。请先退出 NSH 和 Slint，避免同时持有活动配置。

1. 从 [Concord v0.1.0+3](https://github.com/concord-net/concord/releases/tag/v0.1.0%2B3) 下载与你的系统、架构匹配的**独立可执行文件**，保留原文件名，放到应用数据目录的 `engines/concord/`。数据目录由 `MIHOMO_HOME` 指定，默认是用户主目录下的 `.config/mihomo-rs`。例如 Linux x86-64 glibc 对应 `concord-v0.1.0.3-x86_64-unknown-linux-gnu`；Unix 还需赋予执行权限。支持的发行资产为 Linux glibc、macOS、Windows MSVC 各 x86-64 / aarch64。缺失时命令会提示需要的完整路径；安装与启动均不搜索 PATH、不自动下载，不会回退到其他内核。
2. 准备可信的本地 Concord YAML。启动时使用私有运行副本，控制器只绑定回环地址；原始文档不写回控制器地址或凭据。此桌面路径不接管 TUN、透明代理或公网监听。
3. 在仓库根目录运行以下命令（已安装 CLI 时可将 `cargo run --locked -p infiltrator-cli --` 换成 `infiltrator`）：

```bash
cargo run --locked -p infiltrator-cli -- profile concord office --import ./office.yaml
cargo run --locked -p infiltrator-cli -- profile current
cargo run --locked -p infiltrator-nsh
# 或 cargo run --locked -p infiltrator-slint
```

导入先验证可执行文件的 SHA-256 和原生 `-t` 配置检查，再写入独立的 `<configs>/engines/concord/` 并切换活动引用。CLI 不启动服务，请在桌面会话中启动内核。已有同名配置不会被导入覆盖；再次选择用 `infiltrator profile concord office`。切换到已有 Mihomo 配置用 `infiltrator profile use <名称>`。不在 CLI 中安装、升级或独立管理 Concord 服务。

真实 CLI 隔离验收：`CONCORD_TEST_BINARY=/absolute/path/to/concord cargo nextest run --locked -p infiltrator-cli --test concord_cli --run-ignored only`。

## CLI 只读诊断：不初始化、不迁移，同时保留旧格式的真实选择

旧程序 `d6a777e2` 在真实 `doctor run` 进入只读诊断前就初始化了配置目录；合法的旧 TOML 即使只检查语法，也被改写。仅含坏设置时，`doctor run --only config.settings_parse --json` 提前退出 2，stdout 没有报告；静态目录/帮助也被阻断。旧版 JSON 自定义根原先能找到正确 Concord，却依赖先写出 `settings.toml`。同一套见证的对照 `93e94d4aabc1ac47cf9be534de30a6e094ff7ad2`：**2/9 通过、7/9 失败**，两条阳性对照是原有 Concord/Mihomo 检查和显式目录修复。

固定单提交 `4fbcbdd4950172b00e42be667d266b0c7a407b74`（程序树 `85d664666fbdfe3da548db51e14e83635170fdaa`，与实际复验树相同）将 `run/list/explain` 从运行时初始化分离；`fix` 和 `bootstrap` 保留原有显式写入路径。缺失当前 TOML 时，观察器在内存中调用既有 JSON 解码器，依照保存的 `configs_dir` 和选中引用查找内核，不猜测默认内核；存在的 TOML 即使损坏也不会被旧 JSON 遮盖。坏设置以原检查 ID 报 Fail、退出 1，并保留原字节。支持目标上的合成错摘要资产被明确识别为 Concord；这种诊断不执行该资产。

同名见证 ELF SHA-256 红绿相同（`doctor_read_only`：`266f7e301c8b9668bf9b10c556eb9f12b963b7dc87b4addf56fb5476c4d3d3ea`）；实际 CLI ELF 则从 `ae0a9bf871ce7c8fd9e1681ca27ae04da34dbf93eda0fb4e2de038073692e563` 变为 `54d7cad1fd42013df7f1329d208f172bd6d8428aaf7d9f02f80c5fea023233eb`。绿色 **9/9**，nextest `a981bd9c-a859-4c5e-b907-69cbf0dec15e`；既有错误摘要单测 **1/1**（84 未选），`aaadb43e-ea8a-45b1-85ef-5178dc728224`。只用 Linux 本机的合成临时目录，禁止 socket 和执行临时输入；未启动内核、运行 VPN、访问账户或外部目标，不能据此推定其他平台或完整工作区通过。

```sh
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --test doctor_read_only --test doctor_active_engine
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --bin infiltrator -E 'test(=context::concord_doctor::tests::wrong_concord_digest_is_a_failing_diagnostic)'
```

公开定位：[f9fa75e4](https://github.com/zhugenanbei181/music-frog/commit/f9fa75e40c160856eb9666445fdc026e16476b28)。该提交八个改动文件的 Git blob 与上述受测副本逐一相同；这不是对以后累计整棵分支的二进制认证。
