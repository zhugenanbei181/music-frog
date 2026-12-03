# Bevy UI 文档

> 层级：L3

本 crate 只拥有 Bevy 页面实现、通用宿主注入入口和隔离截图工具。桌面 `DesktopProductSession`、Core pump、command sink 与产品可执行入口由 [Bevy desktop host](../../infiltrator-bevy-desktop-host/README.md) 组合；Android driver 只注入 owner IPC client、窗口输入和 Insets。

- [BEVY_UI_FRONTEND.md](BEVY_UI_FRONTEND.md)：ECS、bsn 场景、shader 与资源生命周期章程。
- [BEVY_020_UI_CAPABILITIES.md](BEVY_020_UI_CAPABILITIES.md)：Bevy 0.20 UI 能力唯一权威规范（rem/em 尺寸、ThemeContext 分层主题、headless 控件优先、FixedNode、InlineBox、bsn_list!/Ready/despawn_all）；场景结构守卫（`bevy_bsn_guard.py`）、尺寸通道守卫（`bevy_rem_guard.py`）与强制化台账均以此规范为单一真源。

## 消费端架构纪律

Bevy UI 表面严格作为纯被动消费端：仅消费宿主注入的 `SurfaceSource` 并向 `UiCommandSink` 派发 typed 意图命令；禁止在 ECS System、Resource、Component 或 `bsn!` 场景中派生第二份业务真源或暂存底层未决状态。

- demo 页面矩阵运行 `bash scripts/capture-bevy-matrix.sh`；真实 Mihomo 首页运行 `bash scripts/capture-bevy-live.sh`。产品默认 feature 不包含截图 fixture；页面矩阵显式启用 `capture-tools`，live capture 显式启用 `capture-controller`。截图写入本地 `screenshots/`，默认不入库。
- crate 入口见 [README.md](../README.md)。

## 已归档 FlClash 条目的当前范围（b246 复核）

本节只记录**当前代码范围**，不改 `TODO.md` / `todos/` 的归档身份，不新建任务 ID，
也不把未实现的功能写成已交付。依据为只读侦察
`.evidence/wip/b246-flclash-bevy-gap-recon.md`「Top contradictions」与下列逐行复核；
上游行号指 pinned FlClash `be84736605527034689c95bf27828ff27d912c5e`
的 `git show <commit>:lib/... | nl -ba` 输出（`prism_ui` gitlink 内部未验证）。

- **`FLPARITY-007`（Tools IA / 四端路由闭环）**：归档裁决保留——15 个 `PageId`
  与 Bevy 15 条 `Route` 及闭环挂载确实存在
  （`crates/infiltrator-bevy-ui/src/route.rs:165`、`src/route/mount.rs:129`）。
  但它**不是** pinned v0.9.3 的动态 Tools IA：当前 `src/route/mount.rs:151`
  只把 `&UiPalette` 传给 `tools_page`，`src/pages/about.rs:330`–`:340` 是六条
  写死的 `tool_item_scene`，`:349`–`:376` 只生成图标 + 标题 + 描述，无
  `Button` / `Activate` / `RouteChanged`；`src/pages/settings_index.rs:48` 是注册表
  的静态反查，不是能力读回。上游 Tools 是 `moreToolsSelectorState` 驱动的索引
  加设置/其他分区（`lib/views/tools.dart:69`、`lib/providers/state/navigation.dart:84`）。
  **判定：归档条目按「当批 15 页路由 + 四端接线」范围成立；若把「Tools IA
  四端闭环」读成 v0.9.3 动态能力索引，则当时的静态挂载与它矛盾。**b325 起
  Tools 页改为渲染 `SurfaceSnapshot.navigation_capability.tool_entries`，
  每行是官方 `Button` + `ToolEntryButton`，`Activate` 只发 `RouteChanged`；
  剩余差异只在设置控件分区，见下表第 4 行。
- **`FLPARITY-003` / `FLPARITY-004`（实时请求历史 / DNS 查询历史 parity）**：
  Core 与 presentation 切片确实交付并归档——
  `SurfaceSnapshot.requests` / `dns_query_history`
  （`crates/infiltrator-contract/src/surface_snapshot.rs:694`、`:696`，HEAD
  同值见 `:690`、`:692`）、`project_request_page`
  （`crates/infiltrator-presentation/src/request_tracker_projection.rs:126`）
  与 `project_dns_history_page`
  （`crates/infiltrator-presentation/src/dns_query_history_projection.rs:99`）。
  这仍是 **Core / presentation 范围归档**，本节不重开归档条目。当前 Bevy
  消费状态已由后续切片更新：Requests 有 `Route::Requests` 与
  `src/pages/requests.rs`，DNS 查询历史由 `src/pages/dns_history.rs` 消费
  `project_dns_history_page` 的读回。上游独立的 Resources destination 仍未
  进入本仓 IA；外部资源按产品边界折叠到 Rules 的 Providers 分区，由
  `crates/infiltrator-presentation/src/resource_manifest_projection.rs` 发布
  唯一 provider 清单与批量刷新范围。Geo 数据库的逐资产清单、远程 icon sets、
  remote scripts 与 MITM modules 在该 manifest 中是 typed unavailable，不伪造行。
- **`SPACEUTIL-018` / b218 的 Bevy 12px 记录**：归档身份保留；那是**过期事实**
  而非新任务。HEAD 与工作树 `crates/infiltrator-bevy-ui/src/shell_scene.rs:116`
  的内容列均为 `padding: UiRect::all(rem(space::S16))`，`9c7bb6e` 之前已是
  `Val::Px(space::S16)`；`S12` 只留在胶囊/侧栏（`:246`、`:260`、`:369`、`:406`）。
  跨表面空间利用率标准 §13.1 已作 12px → 16px 的数字勘误，并钉住 Slint/Iced
  两表面像素回执的归档范围；Bevy 像素仍属 `FLPROFILES-002`
  未收口红腿，不在此宣称已消费导出值或通过空间判定。

## Current FlClash desktop IA gaps (b246 recon)

下表是 recon「Top 6 ranked」按当前 Bevy 代码重算的范围表：`Core gap` 指缺
typed owner / readback / 身份，`presentation gap` 指 Core 已发布而 Bevy 未消费，
`mixed` 指两者兼有。每行只描述**当前不存在的消费端**，不宣称实现或像素验收；
全部上游证据来自 recon 的 pinned `lib/...:LINE`，本地证据来自 `src/...:LINE`。

| # | 缺口 | 类型 | 上游证据（pinned FlClash） | 当前 Bevy 证据 |
| --- | --- | --- | --- | --- |
| 1 | `NavigationCapabilitySnapshot` 消费：隐藏 `logs`/`proxies`、active fallback 与 Tools 行 | **已消费（b325）** | `lib/views/navigation.dart:11`、`:25`、`:56`；`lib/providers/state/navigation.dart:24`、`:38`；`lib/models/config.dart:249`；`lib/views/tools.dart:69` | `src/surface.rs` 的 `NavigationCapabilityMirror` 读 `SurfaceSnapshot.navigation_capability`；`src/shell_rail.rs` 的 `sync_sidebar_nav_active` / `sync_sidebar_nav_visibility` / `sync_bottom_nav_visuals` 只按 typed `active_destination` 与 `desktop_rows`/`mobile_rows` 设置 `NavActive` 与行显隐；未观测或失败时诚实回退静态注册表，不伪造能力事实。行集与词仍由 `desktop_items` 发布 |
| 2 | Requests / live-recent feed：**路由、导航行与 typed `RequestFeed` 已交付（b268）**，仍缺上游的 5 个 facet 过滤与 dashboard feed | presentation gap（Core 读回原已在 `surface_snapshot.rs`；缺的是 `RequestHistoryFilter` 的 facet 身份与持久化） | `lib/views/navigation.dart:34`；`lib/views/connection/requests.dart:32`、`:38`、`:89`、`:118`、`:145`、`:161`；`lib/models/config.dart:251`；`lib/views/dashboard/widgets/connections_table.dart:49`、`:61` | **已交付**：`src/route.rs` 的 `Route::Requests`、`src/pages/requests.rs:51` 的 typed `RequestFeed::{Recent,Live}`（两成员枚举，非两个 bool）、导航行由契约注册表 `desktop_items(SurfaceKind::BevyDesktop)` 发布（`SURFACE_LOCAL_REQUESTS`，表面不再自挂私有行）。**仍缺**：上游的 5 条 facet 过滤与「关闭实时」需要契约先给 `RequestHistoryFilter` 的 facet 身份，本表面不自行比对字符串猜测 |
| 3 | Resources + DNS-query-history：DNS 查询历史已消费；外部资源折叠到 Rules Providers，没有上游独立 Resources destination | presentation gap 已裁决（provider 清单 owner 在 presentation；其余资源家族 typed unavailable） | `lib/views/navigation.dart:40`、`:46`；`lib/views/dns_queries.dart:137`；`lib/views/resources.dart:170`、`:183`；`lib/enum/enum.dart:525`；`lib/views/tools.dart:76` | **已交付**：`src/pages/dns_history.rs` 消费 `DnsQueryHistorySnapshot`；`src/pages/rules_providers.rs` 从 `ResourceManifestProjection.rule_providers` 渲染 provider 行；`src/pages/rules.rs` 的 summary 与全部刷新也读同一 manifest。**边界**：本仓无 `Resources` 路由；Geo 逐资产清单、icon sets、remote scripts、MITM modules 为 manifest 的 typed unavailable，不由 Bevy 本地补行 |
| 4 | Tools hub：能力驱动条目已接入；设置控件分区仍小于上游 | **presentation gap（仅设置控件）** | `lib/views/tools.dart:28`、`:49`、`:64`、`:103`、`:117`、`:132`、`:145`、`:158`、`:171`、`:184`、`:197`、`:210`、`:223`、`:236`；`lib/providers/state/navigation.dart:84` | `src/pages/about.rs` 的 `tools_page(&UiPalette, &tool_entries)` 从 owner 发布的 `tool_entries` 生成行；`ToolEntryButton` + `Activate` 经 `RouteChanged` 进入既有 Route；`src/route/mount.rs` 在挂载时从 `NavigationCapabilityMirror::tool_entries_or_default()` 取条目。剩余差异是设置控件分区，不是不可点行 |
| 5 | 11-widget dashboard registry：8 个 typed `OverviewCardKind` 与上游 11 widget 的身份粒度不同 | 存异裁决（`FLCLASH-002` 已归档，不重开） | `lib/enum/enum.dart:450`；`lib/views/dashboard/widget_registry.dart:7`、`:22`、`:53`、`:63`；`lib/models/config.dart:167`、`:239`；`lib/views/dashboard/edit.dart:32`、`:98`、`:405`；`lib/views/dashboard/dashboard.dart:54`、`:77`、`:116`、`:215`、`:294` | `crates/infiltrator-contract/src/overview_layout.rs:32` 有 8 变体、`:53` 有 6 卡 `DEFAULT_ORDER`、`:64` 有 2 个固定控件；Bevy 另有 hero、service health、resource gauges、policy groups 等页身细节块。逐项映射与不补 3 个 widget 的理由见下节 |
| 6 | Shared page-chrome model：控制条散在页身卡片，没有统一的 typed AppBar/控制带投影 | presentation gap（现有逐页 intent/投影足够，无引擎能力缺失） | `lib/views/proxies/proxies.dart:38`、`:116`、`:153`、`:159`；`lib/views/connection/requests.dart:132`–`:138`；`lib/views/profiles/profiles.dart:104`、`:107`；`lib/views/logs.dart:126`–`:128`；`lib/views/dns_queries.dart:137`、`:139`、`:142`；`lib/views/resources.dart:183`、`:185` | `src/shell_scene.rs:293`、`:309`–`:328` 单一全局标题行；`src/chrome.rs:296`、`:329`–`:340` 全局 chrome；控制落在 `src/pages/proxies/scene.rs:61`、`:67`、`:113`、`:115`、`src/pages/profiles.rs:523`–`:539`、`src/pages/logs.rs:229`、`:231`、`src/pages/connections.rs:433`、`:506`；`src/route/mount.rs:151` 的 `tools_page` 收不到快照。可对照 `crates/infiltrator-presentation/src/connection_page_chrome.rs` |

边界：本表不替代 `TODO.md` / `todos/` 台账，不生成任务 ID，不声明
standard/compact 双视口像素回执或真实交互取证；b325 把第 1/4 行的消费端补齐，
但 Bevy 190 帧像素重采仍归 `REL-0711`，本条目不据此宣称完整。Bevy 截图 corpus 的已知缺口
仍按 `GAP-7.7` / `SPACEUTIL-022` 归档记录处理。b268 起 Bevy 随每一帧发布 `CAPTURE_CHROME`
外壳几何回执，并新增 `SPACEUTIL-024`（四项已量到的外壳几何缺陷）与 `SPACEUTIL-025`
（节点网格形态在三个表面各写一遍）两条实测缺口，见 `todos/CODE_TODO.md` §0.2。

### 8 变体 vs 上游 11 widget 差量裁决

上游 pinned v0.9.3 的 11 个 `DashboardWidget`
（`docs/reference/flclash-dashboard-widgets.tsv`，词表 SHA-256
`711a25072bf9086cdee57c25212182a1eed23deb16a779333b314c2f660f2162`）
不是本仓 8 个 `OverviewCardKind` 的一一对应表。上游把“事实块”和“卡片身份”
混在同一个枚举里；本仓把可重排卡片、固定控件和页身细节分别交给
`OverviewCardKind`、`DASHBOARD_FIXED_ORDER` 与页面细节块。差量如下：

| 上游 widget | 本仓落点 | 是否新增 `OverviewCardKind` |
| --- | --- | --- |
| `currentOutbound` | hero（`DashboardHeroProjection`）+ `ActiveExit` 卡 | 否，已由两处组合 |
| `networkSpeed` | `Traffic` 卡 + trend detail band | 否 |
| `outboundMode` | `RoutingIntentSegment` 固定控件 | 否，`DashboardFixed` |
| `vpnButton`（Android-only） | `VpnSurfaceObservation` + Android VPNService | 否，桌面无此 widget；平台边界 |
| `networkTakeover`（desktop） | `MasterSwitches` 固定控件 | 否，`DashboardFixed` |
| `serviceStatus` | `OverviewServiceHealthCard` 页身细节 | 否，不是可重排卡 |
| `profiles` | Profiles destination + `ProfileQuickCardProjection`（Slint） | 否，Bevy 不把 profile 事实再做成概览卡 |
| `proxyGroups` | `OverviewPolicyGroupCard` 页身细节 + picker | 否，不是可重排卡 |
| `connectionStats` | `Metrics` 的 Connections chip | 否，合并在 Metrics |
| `intranetIp` | LAN share projection（目标页/destination 事实） | 否，Bevy 概览不复制 LAN 事实 |
| `memoryInfo` | `Metrics` 的 Memory/CPU chips + resource gauges | 否，合并在 Metrics |

本仓另有 3 个上游没有独立 widget 的卡片身份：`PublicIp`（公网 IP 隐私/ISP）、
`Topology`（路由拓扑链）与 `Quota`（订阅配额）。因此 11 → 8 **不是覆盖缺失**，
而是“事实组合 + 平台边界 + destination 归属”后的身份收敛；反过来补 3 个
`DashboardWidget` 式卡片会重复 `serviceStatus` / `profiles` / `connectionStats`
的事实，造出第二个注册表。**裁决：不补这 3 个 `OverviewCardKind`，不新增页面布局
或视觉；`FLCLASH-002` 的“存异、本仓更强”结论保持不变。** Bevy 与 Slint 在
`profiles` / `intranetIp` 的承载位置不同属可接受差异，本条不把 destination
事实迁回概览。
