# Android 产品与宿主规则

> 层级：L3

本文定义 Android 的进程、系统资源、输入和设备验收契约；它不是实现状态报告。两种产品各自的构建入口见[工程地图](../README.md)。

## Owner 与进程

```text
NSH / Slint UI process
        │ typed command, result, snapshot
        ▼
:vpn — Rust application/composition + Android host/VpnService
        │ Mihomo controller adapter
        ▼
Mihomo child process
```

- `:vpn` 是唯一 Rust Core、VPN 与 Mihomo 生命周期 owner；Profiles、DNS、Fake-IP、TUN、Rules/providers、app routing 与 WebDAV 持久化数据均由它读写。NSH 和 Slint 通过 typed owner IPC 传递意图与不可变结果；UI 不直接访问 Mihomo REST/WebSocket，也不复制业务状态机。
- Rust → Kotlin host 操作统一使用 Serde-tagged `AndroidBridgeCall`、request ID 与 typed completion；业务调用经 Application 所有的有界 dispatcher 异步回调，Rust 不同步等待 Binder。快速进程元数据仍走短 JNI 调用。dispatcher 将同一个 Android elapsed-realtime deadline 传给持久 Binder client；timeout/cancel 以原 request ID 撤销并丢弃迟到回执，不以缓存值伪造成功。该源码与隔离 JVM 回归不代替 APK 或设备 Binder death/rebind 验收。
- 宿主角色使用 `UiClient`、`CoreOwner`、`Unsupported` typed enum；未知角色 fail closed。Host Messenger 当前协议为 `AndroidHostProtocolVersion::V10`，owner operation 数据协议为 V6；旧版本 client fail closed，不保留 wire fallback。`ShellObservation` 在线路上以显式 enum 编码，生命周期 snapshot 的 128 位 session token 用十进制字符串避免 JSON 精度丢失。Core-scoped 产品控制使用不含 StopProxy 的 `AndroidProductControlIntent`，绑定 Core identity/generation/session；用户停止走独立 typed `STOP_VPN_SERVICE` owner 请求，由 `:vpn` coordinator 原子选择当前 VPN generation 并返回 stop terminal 与 readback。生命周期回读使用 owner-authored snapshot；`AndroidCoreProcessState` 只在 owner 进程通过 JNI 读取。`:vpn` startup 先完成 exact child observation、VPN terminal readback 与 schema-v2 Managed proof recovery，Rust `SharedCore` ingress 在 `Recovering` 阶段 fail closed。上述契约不替代 Binder death/rebind 的设备验收。
- 两种 UI 共用根 Cargo.lock 和同一个 Android bridge crate，每个产物只打开一种渲染 feature。UI 依赖均关闭桌面默认 features，渲染层只消费 owner 注入的 SurfaceSnapshot 和命令回执，不能在 UI 进程创建 Application、Core 或第二个 VPN owner。
- Core snapshot 带 owner-authored generation、session token 与 revision。同一代次和 session 内，revision 只能递增；相同 revision 只接受完全相同的 lifecycle 快照。启动 Intent、Binder 可用或前台通知都不代表代理已生效。
- 服务可在没有 Activity 时初始化。Activity 退出不停止已授权的 VPN；明确停止、权限撤销和服务失败分别返回实际终态。
- Binder、JNI 引用、监听器、线程和文件描述符由创建它们的 owner 成对释放；UI 生命周期清理不能关闭服务持有的资源。

## Owner IPC 契约

### Profiles 与订阅

Profiles 与订阅操作通过 `AndroidOwnerOperation` 的 Serde enum 走 `:vpn` Messenger owner，返回 typed 结果与 Profiles snapshot；请求绑定 client/owner session、Core generation 与 owner data revision。V6 `ProfileSelect` 携带 `AndroidProfileSelectionTarget::{Mihomo, SingBox}` 与校验后的 profile ID，成功回执返回实际 active engine/profile/revision。live owner profile replacement 统一走 `ActiveProfileBackendSelector::replace_owner_for_profile`；sing-box 同引擎 selection 也经该事务重建 `:vpn` owner，Mihomo 同引擎选择走共享 ProfileApplication。未知协议版本、variant 或附加字段一律拒绝，UI 进程缺 bridge 时 fail closed。实现见 [owner_operation.rs](../../crates/infiltrator-android/src/uniffi_api/owner_operation.rs)、[profiles.rs](../../crates/infiltrator-android/src/uniffi_api/profiles.rs) 和 [MihomoControlService.kt](../app/src/main/java/com/musicfrog/infiltrator/MihomoControlService.kt)。

### Age credential owner operation

Age 凭据使用独立的 `ExecuteProfileAgeCredentialOwnerOperation` V10 Messenger request。scope、Profile selection 和 credential revision 放入严格解码的 metadata JSON；私钥以单次 `ByteArray` 经 UI bridge、Binder 与 JNI 直接送入 `:vpn`，绝不放入 JSON、日志或 snapshot。`:vpn` 侧验证 Core scope、session/generation、owner data revision 与配置事务 fence，再构造零化的 `AgePrivateKey` 并调用共享 ProfileApplication；回执只含非敏感状态与 revision。拒绝、排队取消、service 关闭及执行终态都会清除所持有的 key buffer。此源码与 JVM/nextest 回归不能代替 ARM64 Binder 设备验收。实现见 [profile_age_credential_owner.rs](../../crates/infiltrator-android/src/uniffi_api/profile_age_credential_owner.rs)、[MihomoControlClient.kt](../app/src/main/java/com/musicfrog/infiltrator/MihomoControlClient.kt)、[MihomoControlService.kt](../app/src/main/java/com/musicfrog/infiltrator/MihomoControlService.kt) 和 [AndroidBridgeCallDispatcher.kt](../app/src/main/java/com/musicfrog/infiltrator/AndroidBridgeCallDispatcher.kt)。

### DNS 与 Fake-IP

`AndroidOwnerOperation::{DnsSettings, DnsSettingsSave, FakeIpSettings, FakeIpSettingsSave, FakeIpCacheClear}` 通过 V6 typed owner wire 进出 `:vpn`。读取和配置写入返回 DNS/Fake-IP snapshot；cache clear 返回 typed mutation receipt，并在确有文件删除时推进 owner data revision。对应的 per-action UniFFI exports 与 UDL 方法已退役。`TunSettings` / `TunSettingsSave` 也由唯一 `:vpn` owner 读取/写入，并返回同 revision 的 TUN settings snapshot。TUN DTO 只包含 MTU、stack 和路由选项；IPv6 与 DNS server 留在 DNS 配置域，避免两路分别写入同一事实。TUN 配置写失败仍推进 owner data revision，因为配置应用可能已发生副作用但 readback 失败；UI 会显示 owner 实际读回并保留失败状态。未知版本、variant、DTO 字段以及过期 revision 在操作执行前拒绝。实现见 [settings.rs](../../crates/infiltrator-android/src/uniffi_api/settings.rs)、[owner_operation.rs](../../crates/infiltrator-android/src/uniffi_api/owner_operation.rs) 与 [vpn.rs](../../crates/infiltrator-android/src/uniffi_api/vpn.rs)。


### Rules 与 rule providers

Rules 与 RuleProviders 分开读回，不能把同一 revision 误当成同一份数据。共享应用写入必须匹配 owner session、Core generation 和 owner data revision，并等待权威读回。宿主操作包括 `RulesList`、`RulesSave`、`RuleProviders` 和 `RuleProvidersSave`；未知 operation、非法 JSON variant 和无效数值须在写入前拒绝。页面不直接访问设备上的配置文件。见 [宿主规则](../../crates/infiltrator-android/src/uniffi_api/rules.rs)、[操作校验](../../crates/infiltrator-android/src/uniffi_api/owner_operation/wire_validation.rs) 和 [NSH 规则页](../../crates/infiltrator-nsh/src/pages/rules.rs)。

### WebDAV Sync

WebDAV 设置读取、保存、连接测试与同步由 owner 执行。宿主以 `AndroidOwnerOperation` 封装操作，校验 session、Core generation、domain、revision 和 readback。NSH 的同步和审阅界面通过共享命令与快照交互，不在页面持有设备上的远端凭据。实现见 [操作契约](../../crates/infiltrator-android/src/uniffi_api/owner_operation.rs)、[WebDAV 宿主](../../crates/infiltrator-android/src/uniffi_api/webdav.rs)、[同步页面](../../crates/infiltrator-nsh/src/pages/sync.rs) 和 [审阅读回](../../crates/infiltrator-nsh/src/pages/sync_review.rs)。

### Per-app routing

宿主路由端口使用 `AndroidOwnerOperation::{AppRoutingSnapshot, AppRoutingModeSet, AppRoutingPackagesSet}`，与 Profiles、DNS、Rules、TUN 共用 V6 session/generation/data revision fence 和 owner-authored readback。批量选择使用 `AndroidAppRoutingPackageSelection::{Selected, Unselected}`；跨端 `CommandIntent`/`SurfaceSnapshot` 的 routing mode/rule/selection 也是共享 Rust enum。**契约要求** VpnService 用 `android_vpn_routing_snapshot` 返回的独立 routing revision 取得 `AndroidVpnRoutingActivationLease` 才能调用 `Builder.establish()`；租约覆盖数据面 ready 与 Kotlin `Running` 发布，释放失败保留 lease 并进入 cleanup retry，不能回滚已就绪数据面或伪报 stopped。真实 TUN/FD 与设备多应用流量证据仍 OPEN。实现见 [app_routing.rs](../../crates/infiltrator-android/src/uniffi_api/app_routing.rs)、[owner_operation.rs](../../crates/infiltrator-android/src/uniffi_api/owner_operation.rs)、[路由操作](../../crates/infiltrator-android/src/uniffi_api/owner_operation/app_routing.rs)、[NSH 分应用路由](../../crates/infiltrator-nsh/src/pages/app_routing.rs)、[MihomoVpnService.kt](../app/src/main/java/com/musicfrog/infiltrator/MihomoVpnService.kt) 和 [VpnServiceConfiguration.kt](../app/src/main/java/com/musicfrog/infiltrator/VpnServiceConfiguration.kt)。

### 仍需 owner IPC 的持久化入口

以下生产入口仍可能在 UI 进程直接构造 application/store 并读写共享数据；不能因 Core、Profiles 或 DNS/Fake-IP 已唯一化而视为完成：

- VPN session readback：`vpn_session_status` 的 Kotlin observation 已读取 owner service 状态枚举，但 Rust revision/附加元数据仍保存在调用进程，尚不是 owner-authored revisioned `VpnOwnerSnapshot`。TUN settings 已通过 `AndroidOwnerOperation::{TunSettings, TunSettingsSave}` 迁到唯一 owner。入口见 [vpn.rs](../../crates/infiltrator-android/src/uniffi_api/vpn.rs) 和 [owner_operation.rs](../../crates/infiltrator-android/src/uniffi_api/owner_operation.rs)。

Android 的日志清空与连接关闭统一经 CoreScope 绑定的 `AndroidProductCommand` 发送到 `:vpn` owner，并校验同一 Core activation 的终态；不再为这些动作暴露逐项 UniFFI 函数。`ip_check` 是独立公网探测入口。

## VPN 与 Core 生命周期

- 只有明确的用户意图启动代理。NSH 与 Slint 共用 `AndroidVpnAuthorizationFlow`：当前可见 Activity 检查 `VpnService.prepare()`、发起系统授权、处理通知权限，再提交 typed `START_PROXY`；`:vpn` owner 回读必须确认 VPN 状态为 `RUNNING` 且前台保护有效，UI 才接受启动成功。`READ_VPN_AUTHORIZATION` 是纯读取；只有实际启动请求遇到未授权时，owner 才通知可见 Activity 发起授权。
- Android VPN consent 返回只区分已授权与未授权；系统将拒绝和关闭授权界面都报告为同一未授权结果，产品不伪称能进一步区分。此结果与授权查询失败、前台服务启动失败、TUN 建立失败、内核未就绪和用户停止保持不同的 typed 状态。
- Android 通知权限回调同样只提供已授予或未授予；拒绝或关闭提示统一记为 `NotGranted`。通知权限提示无法启动时，NSH/Slint 共用 flow 会把原因记为 warning 并继续提交 VPN 启动；提示结果和提示启动失败都不阻断 VPN 前台服务。
- NSH 继承 Activity，Slint 继承 NativeActivity。系统结果适配回调统一由 NativeSurfaceActivity 提供，授权排序、状态和启动/回读逻辑由共享 flow 实现。
- VPN service 的显式 Start/Stop 请求通过 typed enum extra 和 lifecycle generation 表达；无命令启动只有在 Android 确认 always-on 或旧版系统的 unflagged service delivery 下，才恢复唯一 `:vpn` owner 并复用 Rust `StartProxy`，其他情况 typed fail closed。系统托管的通知不提供本地 Stop；普通 ControlService sticky 重建只恢复 owner host，不启动 Core 或代理。
- `VpnService` 持有系统授权、前台通知、路由/DNS/MTU 与 TUN fd；Rust application 管理配置事务和 Core 结果。路由读取与 package Builder 计划使用 typed `Ready/Failed`，失败会阻止 TUN 建立并进入清理；`Builder.establish()` 前获取的 CoreOwner routing activation lease 会阻止并发路由写入，并覆盖 TUN fd 交接和 Rust worker 启动。fd 的复制、转移与关闭责任唯一，失败、停止、撤销和重启都回收实际持有的描述符。
- Android routing plan 在所有 package mode 下都排除自身 app UID，因此 Mihomo/tun2proxy upstream sockets 不会重新进入自己的 TUN。当前没有把这些 sockets 显式绑定到某个 `Network`，由 Android 管理默认 underlay handover；[VpnService API](https://developer.android.com/reference/android/net/VpnService) 规定只有显式绑定 upstream socket 时才需调用 `setUnderlyingNetworks`。未来若引入该绑定，再增加 network callback seam 并覆盖 network loss/rebind。
- `MihomoVpnService` 只在已 admission 的串行 Start/Cleanup transaction 持有 `PARTIAL_WAKE_LOCK`，最多 45 秒；每个任务的 `finally` 提前释放，Android 定时过期是进程/任务异常退出的兜底。空闲 VPN 不持锁，不能把 WakeLock 存活当成 Core/VPN 成功状态；`WAKE_LOCK` 由主 Manifest 声明并进入 flavor contract guard。
- `prepare_vpn()` 与 `start_vpn(fd)` 必须消费同一份不可变 `VpnConfiguration`。Prepared config 一次性绑定 VPN generation、Core identity/generation/session 与同一 owner serializer 下读取的 `OWNER_DATA_REVISION`；配置、TUN 或 DNS 在 prepare 后变化时，Builder 前 admission 必须 typed 拒绝旧 revision 且不建立 TUN。admission lease 会阻止 owner 写入并以 typed Busy 回执拒绝，持续到 Rust data-plane readiness receipt 后由 Service 的 finally 路径释放；Start consume 仍复核 request、generation 和 revision。配置修改、Core 重启、Stop、Revoke 或重复消费必须让旧准备事务 fail closed。`VpnStartReceipt::Started` 只能在 TUN worker 已越过真实初始化/ready 边界后产生，thread spawn、FD handoff 或固定延迟不能充当 readiness。
- Owner-first Stop 是唯一正式停止路径：`:vpn` coordinator 停止对应 worker 并关闭唯一 FD，Rust 随后验证 owner terminal readback；owner IPC 不可用时 best-effort 本地清理不得伪造 Stopped/Running。系统撤权只有在 worker/FD 清理完成后才发布 Revoked；清理失败须记录可重试的 typed failure，不能无条件发布终态。
- JNI VPN Start 与 Builder 配置结果使用共享 Rust `VpnStartOutcome`、`VpnConfigurationApplyOutcome` enum；Stop 使用 Serde-tagged `VpnOwnerStopReceipt` sum enum，`Stopped` 必须携带 owner snapshot，失败终态携带 typed failure，并按变体明确是否有 readback。服务状态统一读取 typed `AndroidVpnServiceState`，设置页只管理 Mihomo TUN 配置，不直接切换 VPN service。
- 每个 `AndroidBridge` adapter 都必须显式应用 VPN Builder 配置并回报前台服务状态；这两项回调没有默认成功实现。
- `MihomoVpnService` 在用户启动前检查 VPN 授权；用户启动或 Android always-on 系统恢复时才进入前台。Android 14+ 的 `systemExempted` 服务类型须同时出现在 manifest、对应 `FOREGROUND_SERVICE_SYSTEM_EXEMPTED` 权限及 `startForeground()` 调用中。通知权限被拒或提示无法启动时，VPN 启动仍可继续，UI 明确提示状态通知可能被系统隐藏；只有 VPN consent prompt 启动失败会阻断该授权 flow 的 Service start。
- Core readiness 以真实 controller 探测和配置读回确认；Kotlin 子进程 spawn 回执、固定延时、进程存活、通知或 VPN 图标都不能充当成功证据。readiness 超时或失败时 Rust `CoreApplication` 停止刚启动的子进程，再发布 typed `Failed`；实际流量仍须验证 DNS 和无回环。
- `START_STICKY`、系统重建和网络变化只触发恢复流程，不证明 VPN 自动恢复成功。恢复后必须重新读取状态，并拒绝上一个 session 的操作。

## Activity、输入与后台

- Native host 以 `NativeActivityPhase` 和 `NativeWindowFocus` 发布生命周期观察；可见性由 phase 推导，`onDestroy` 在宿主观察资源释放前送达 Rust，Rust 按 generation 丢弃旧 Activity 事件并拒绝非法 phase 跳转。页面局部草稿须由对应页面管理，不能用 Surface 销毁代替 Core 提交。真机生命周期循环须有设备证据。
- 文本输入使用真实 Android `InputConnection` 或等效 GameTextInput 接线，覆盖 IME 组合、提交、选区、粘贴和系统返回。状态变量或合成按键不能证明真机输入可用。
- `WindowInsets` 分别表达系统安全区和 IME 区域；剪贴板通过 Android 宿主访问系统 `ClipboardManager`。复制成功须等系统写入结果，缺失和失败显式返回。
- 前后台与可见页面驱动 UI cadence 和观察订阅。静态页面不空转轮询；VPN 服务只保留必要工作。异步队列和快照有界，列表保留完整数据并以稳定业务身份回收可见实体。
- NSH 的原生 View 与 Slint 的原生窗口分别验收。性能与功耗结论必须来自绑定当前 APK 和设备条件的实测。

## 验收与自动化入口

- 构建、JVM、Lint 和单测入口见[工程地图](../README.md)。打包后逐 ABI 检查主库与锁定的 Mihomo 资源；NSH 必须导出 JNI 初始化、创建与 runRust，Slint 必须导出 NativeActivity 创建函数。两种入口不能混装。
- [离线模拟器流程](../../scripts/android/README.md) 按产品分别保存启动、导航、列表、系统弹窗和终态证据。缺少节点、像素变化或 owner 读回必须标为未证明。
- 真机生命周期、VPN 授权与撤销、键盘组合输入、系统返回、前后台和进程重建须逐 APK 单独验收；模拟器、合成输入、JVM 测试和静态 guard 不具备替代效力。
