# infiltrator-nsh

> 层级：L3

Shell：第四个桌面表面，纯 Rust NSH（Native Shell）0.9 应用，不链接 JavaScript VM。表面只持有呈现状态：渲染宿主发布的 `SurfaceSnapshot`，并通过共享 `CommandIntent` 提交意图；业务事实与文案投影全部来自共享 owner（生命周期、路由意图与核心控制经既有 presentation 投影渲染，与其它桌面表面同一真源）。

当前进度：全部 18 条路由均有真实页面（侧栏、Overview 与其余共享页、折叠四页、Traffic/Editor/Runtime 表面本地页），只渲染快照与 typed 意图支撑的控件，未接线处不渲染假控件。本地证据只有无头行为测试与守卫（结论「部分」）：像素回执（standard/compact 双视口）尚未取得，统一验证批次待跑；Iced 在 NSH 全页等价并验真前保留，不提前删除。

未接线缺口按「能力在哪一层」如实分类，不把本表面未接线写成底层没有能力：

- 契约与框架都已有能力、本表面尚未接线（下一个可执行动作是接线与测试）：Dns hosts 编辑（`dns_hosts` 读回 + `ApplyDnsSettings.hosts` + 共享 `DnsHostsEditor`）；Dns 泄漏查询（`dns_leak` 读回 + `TestDnsLeak`）、`proxy-server-nameserver` 与 `direct-nameserver` 两列表编辑（`ApplyDnsSettings` 已有这两个字段）；`default-nameserver` 引导列表的写入在 `DnsSettingsPatch` 里没有字段，只能经 `ApplyProfileConfiguration` 的 `DnsPatch.default_nameserver` 走另一条契约路径；Runtime 内核回滚与更新检查（`RollbackCore`/`CheckUpdates`，读回已在 `versions`；安装/激活/卸载在 `CommandIntent` 里没有对应变体，契约层缺位）；Settings 控制器策略（`ApplyControllerEndpoint`）与 MTU 探测行（`ProbeTunMtu`）；Profiles fetch 设置/调度/过滤（`UpdateSubscriptionFetchSettings`/`UpdateSubscriptionSchedule`/`SaveSubscriptionFilter`）与剪贴板导入通道（`SubscriptionImportChannel::Clipboard`，框架 `clipboard_text()` 可达）；Editor Mixin/过滤边栏（`LoadProfileOptions`/`SaveMixinOverlay`）；Sync 快照恢复与差异（`PrepareSnapshotRestore`/`ConfirmSnapshotRestore`/`CancelSnapshotRestore`/`LoadSnapshotDiff`）；AppRouting 包选择（`SetAppRoutingPackageSelection`）、UWP 回环（`ScanUwpApps`/`SetUwpAppExemption`）与进程搜索/系统进程开关（共享 `AppRoutingPageModel` 已备 `edit_app_filter`/`visible_apps`/`include_system`）；Traffic 图表（框架 `nsh-base` `plot` 模块存在，本 crate 未启用 `plot` 特性）。
- 契约尚无共享意图或读回，本表面只能如实只读（须先在底层立项，不得在 UI 侧造第二真源）：开机自启动——共享契约无读写意图，共享 reader 把 `SettingsPageSnapshot.autostart` 硬编码为 `false`，因此本表面这一行显示的是常量而非观测值；Iced 与 Slint 各自绕过契约直接调平台自启动助手，属各表面私有旁路，不是共享真源；Settings 内核通道切换（契约无切换意图）；Sync 凭证编辑（契约无 WebDAV 凭证意图）；Sync 字段级三方合并（契约无合并意图）。
- 宿主集成（本表面不具备，属引擎/宿主工作）：调色板视觉应用、侧栏折叠视觉、主题在 NSH 引擎内的落地。
- Logs 使用共享 `LogFollowState` 和真实滚动容器，上滑暂停跟随，支持显式锁定和恢复。无头回归命令：`cargo nextest run --locked --build-jobs 4 --test-threads 4 -p infiltrator-nsh --no-default-features --test log_follow`。
- 形态差异（非缺口，如实说明）：Proxies 检查为行内展开而非模态；Traffic 现为逐桶文本行；Logs 导出为内联面板而非模态覆盖层。
- 契约意图覆盖：`CommandIntent` 共 145 个变体，本表面生产代码点名 63 个，经本页实际使用的共享模型间接下发 5 个（`LogExportActions` 的 `PrepareLogExport`/`SaveLogExport`/`CancelLogExport`、核心控制投影的 `StartCore`/`StopCore`），合计可下发 68 个，其余 77 个未消费（含脚本沙箱、测速、Overview 卡片编排、命名覆盖、聚合配置、VPN/UWP/PAC、网络漫游与路由修复、证书解析等）；是否补齐由 `NSH-002` 后续子片裁决；77 个未消费变体的逐名清单与分组归属登记在看板 `NSH-002` 明细，不在本页复制第二份。另有一组契约缺位不在该 77 个之列（无对应变体）：开机自启动读写、内核通道切换、内核安装/激活/卸载、Sync WebDAV 凭证编辑、字段级三方合并、`default-nameserver` 写入路径。

构建与运行：`cargo run -p infiltrator-nsh`；无头行为测试在 `tests/flows.rs`。`desktop-backend` 特性装配共享桌面产品会话（`infiltrator-desktop`）与各平台运行后端。


## 桌面预览自检（非发行）

在仓库根目录执行 `python3 scripts/preflight_nsh_bundle.py` 核对非产品身份；加 `--build` 用已缓存依赖离线编译宿主机调试版，临时复制并核验 SHA-256 后清理。若要复用已有的绝对路径 `CARGO_TARGET_DIR`，显式加 `--build --reuse-target`。不启动应用，不安装，不发布；单个可执行文件的复制验证不等同于可分发安装包、真机验收或归档回执。
