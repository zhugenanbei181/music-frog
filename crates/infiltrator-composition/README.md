# infiltrator-composition

> 层级：L3

组合 application 与具体 outbound/host adapter，建立产品运行时和数据流。`ProductSurfaceReader` 在此实现跨页面 `SurfaceReader` port，汇集 application 用例的观测并组装 contract 快照；Doctor 与日志页面的纯展示折叠调用 presentation，application 不持有页面快照 assembler。日志页由这里把 Core 快照与原始 scope-fenced 日志事实交给 presentation 统一投影。Mihomo、sing-box 与 Concord 都实现中性 `lurker-core-ports::engine_backend::EngineBackendProvider`，并生成相同的产品扩展 `ProductEngineBackendPorts`（中性 core bundle + native configuration transaction + rule-provider/geo 操作）；engine-specific process、native config、controller API 和 version owner 由组合根装配，`lurker-engine-runtime::registry::EngineBackendProviderRegistry` 只按 `EngineId` 分派。每个产品 root 显式选择 provider，并在 Core actor 建立后绑定 typed engine-operation scope 与配置事务 owner。Desktop 产品按持久化 active-profile reference 选择三个引擎之一；Android `:vpn` 现按同一引用 dispatch Mihomo 或 sing-box Core lifecycle。Android `:vpn` sing-box Core lifecycle 与 typed version-management owner operations 已接入；running runtime operations 和 app UI 版本安装/激活入口仍未接入。

业务规则留在 application；UI 不得自行创建 engine client、backend provider 或第二套命令服务。缺失的 owner binding 和未验证能力保持 typed `Unsupported`。

Production-provider conformance 已验证 Mihomo 与 sing-box 的 engine/instance identity 绑定及 typed profile transaction 行为。Focused fake suite run `91abed5f-ac17-4006-844e-f09a590e037e` 与 SHA-locked real-process suite run `a7e148c8-4bd5-48b5-9560-271d01ec88e4` 均为 2/2。此结果验证 provider contract，不代替具体产品根的目标版本、进程所有权和设备验收；未接入的 sing-box operation 仍 fail closed。

sing-box 生产配置通过 `ConfigManager::with_profile_codec_and_store` 注入 JSON codec，再把其共享 `EngineProfileStore` 交给 provider native transaction；通用文件与 `ProfileStore` 实现归 `infiltrator-profile-store`，`ConfigManager` 不实现该共享 port。组合 conformance 使用真实 engine-scoped 文件存储与共享 active-reference CAS、fake SecureStore 和 fake CLI validator，验证 Core engine/instance identity、workspace lease、原始 JSON/sidecar 与 native config 的逐字节读回；Core 保持 Stopped。Android 产品路径另由 Android owner fake/JVM 与 Rust nextest 覆盖，仍缺 Android target、APK 和设备进程验收。

`concord` 使用独立的 `concord-yaml` v1 文档与官方发行资产；构造后端前先校验目标与 SHA-256，再以私有运行副本完成原生检查。运行中的文档不可变，换配置须重建 owner。编辑事务、规则提供方、Geo 更新、内置安装等未接入操作明确返回 Unsupported，不会被转发到 Mihomo。详见 [CLI 配置选择](../infiltrator-cli/README.md)。

支持声明见 [45 项操作声明](../concord-driver/adapter-operation-declarations.json)，[目标证据锁](../../packaging/concord-evidence-assets.json) 将发行标签和控制器报告的版本分开。桌面能力和实际端口装配均校验同一份类型化证据，其他目标不能继承 Linux x86-64 的运行结果。

## 0.80：离线改选不能劫持桌面恢复请求

恢复请求选好配置 B 之后，另一条合法的离线选择可以在 provider 获得独占租约之前选中同内核配置 C。现在会在该租约内对比完整选择回执（内核、配置、修订）。如果 B@2 已变成 C@3，或经 C 又选回了 B@4，过期请求都返回可重试的 `NotReady`，保持新选择且不构造 provider；针对最新选择发出的新请求仍然有效。

用例使用内存配置和计数型 fake provider，不启动内核、不访问系统代理、桌面或网络。下列两条分别运行该交错与所属选择器回归组：

```sh
cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --lib -E 'test(/unowned_recovery::retry_does_not_dispatch_/)'
cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --lib -E 'test(/^active_profile_backend::tests::/)'
```

在只含修复前生产代码 `d6a777e2f2fff13559e2df979c059a387b0a0fa7` 和同一组测试的隔离树中，两例均失败：一次交付了 C@3，另一次交付了 B@4，各构造 1 个 fake provider。修复后两例均通过；选择器组 31/31（含这两例，非全包测试）。这是组合层证据，不代表测试了真实进程启动。

恢复还须核对**已准备的文档**，不是同一配置名就可以接手新内容：准备 B v1、全局仍选 A 时，对 B 的合法离线保存可以发生在恢复预检与 provider 准入之间。准入时在独占租约内对比已重读的完整文档，不改写 v2；若不符就让调用方重新准备。运行 `cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --lib -E 'test(/^active_profile_backend::tests::recovery_document::/)'`。两项用例使用真实临时文件存储和桌面 sing-box 控制器策略解析，覆盖编辑先于/晚于预检，以及用 v2 重新准备后的成功路径；不打开控制器端口，不启动内核。

若恢复的是已写入日志的 `BindingNew`，释放从未启动的候选只授权接手原选择，不授权重新选中它。用例把同内核的另一配置 C 安排在释放前、后分别选择：释放前，普通写入被拒；释放后，C 的合法修订必须保留，旧请求返回可重试的 `NotReady` 而不构造 provider，新请求仍可接手 C。复跑：`cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --lib -E 'test(/^active_profile_backend::tests::released_reservation::/)'`。此项使用生产选择器、内存日志和计数型假 provider，不代表真实内核运行。

文件层复验使用同一隔离临时根的两次独立存储打开：由正常 API 落下 `BindingNew`，释放前普通改选被拒，释放后允许选 C；用第三次打开和原始日志 JSON 读回选择。原选择器曾把已提交的 C@3 覆盖为旧 B@4；守住释放回执后，磁盘保留 C，只有新请求能接手。另在 `OldStopped` 证实：即便 B 还不是当前配置，普通编辑也不能穿过切换阶段。复跑：`cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --lib -E 'test(/^active_profile_backend::tests::released_reservation_files::/)'`。这里使用真实文件，不启动内核，不连接控制器。
