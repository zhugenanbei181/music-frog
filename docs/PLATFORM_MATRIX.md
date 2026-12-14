# 平台与交付状态

> 层级：L2

平台结论分别记录编译、安装包、行为和目标设备证据；其中一项通过不代表其它项完成。

**Apple target 暂缓**：自动 CI 与 release 当前不构建 macOS/iOS 产物；Windows、Linux、Android 是现行自动发行目标。恢复 Apple 构建前更新本表并取得目标产物证据；`apple-ci-deferral-guard.py` 防止 workflow 意外加回。

### iOS 0.70 裁决（2026-12-02）

**结论：0.70 不交付 iOS 产品载体，保留既有 Rust host seam 作为后续实现边界。**

- **UI 载体**：不新增 SwiftUI、WebView 或 Slint iOS 工程。`infiltrator-ios` 当前只有 host adapter 与 C ABI 骨架，没有可构建的应用 target、签名材料或应用包；在 0.70 内新建载体只会把未裁决的进程模型和权限模型带进发布物。
- **进程模型**：未来采用独立 UI app + `NEPacketTunnelProvider` extension。`IosBridge` 继续只承载跨进程的稳定命令/读回；extension 生命周期、entitlement 与 VPN 配置必须由原生宿主注入，不进入 application/UI 业务层。
- **当前缺口（不冒充支持）**：缺 `ProfileStore`/`SettingsStore`/备份恢复/命令 ingress/`SurfaceSnapshot`/`SurfaceReader`/VPN/TUN 的 iOS 产品组合；现有 626 行仅覆盖 CoreProcess、SecureStore、DataDir、MTU、offline-startup 与 capability 的最小 seam。上述缺口在 target 解禁后按 Core-first 顺序补，不在 iOS UI 里造影子状态。
- **解锁条件**：Apple target 解禁、macOS 工具链/签名与 NetworkExtension 包结构回执到位；在此之前平台四格保持 `Unsupported`，`GAP-3.2` 继续留在[斗战胜佛](../todos/CODE_TODO_BLOCKED.md)，不以“计划中”占用 0.70 可推队列。

> **2026-12-03 当前基线（b329）**：Android 构建工具链为 JDK `21.0.13.1+2` / NDK `30.0.16248370` / cmdline-tools `24.0`（`17093898`），GMD 模拟器 `37.4.2`；Compose debug 的 universal/arm64/x86_64 APK 已产出（universal SHA-256 `47dbc1bc…`）。下方 Android 行中的 NDK 29、旧 APK 与「Geo Globe 0/0」是历史证据；Bevy 地球页当前是 typed geo observation owner 缺失导致的永久空态，不是 0/0 占位。最新三 flavor release 与真机回执仍未完成。

| 平台 | 产品与交付 | 当前状态 / 下一证据 |
| --- | --- | --- |
| Linux desktop | Iced、Bevy、Slint；AppImage、Deb、tarball 携带锁定 Mihomo 资产；发行目标 x86_64 与 aarch64（arm64 走原生 ARM64 runner） | Slint 完整导入 Lumen 页面并接入共享 DesktopProductSession，运行时与构建 crate 固定到最新稳定版 `1.19.1`；Mihomo/sing-box 真实进程 owner switch smoke 已通过。本机 `x86_64-unknown-linux-gnu.2.17` 交叉 check 已用 Zig `0.17.1` + `cargo-zigbuild 0.24.1` 复跑通过。三产品当前源码的 x86_64 deb/AppImage staged install、窗口启动、Iced tray/notify/proxy-isolation 私有合成器冒烟已通过；Linux TUN typed 探针已接入，当前 `uid=1000` 无 required capability 只能 `PermissionRequired`。真实桌面/TUN target、aarch64 目标产物与三表面像素仍未证明，归 `REL-0775`／`REL-0710`～`0712`；详细 Core 能力边界见 [Core 后端契约](CORE_BACKENDS.md) |
| Windows desktop | Iced、Bevy、Slint；NSIS/ZIP 携带对应内核与来源信息 | Slint 完整导入页面并接入共享桌面 owner，x86_64/aarch64 发行目标已登记；目标构建、NSIS 安装、升级回滚及系统集成待验证。本地现有 NSIS 证据仅对应此前产品版本 |
| macOS desktop | Iced、Bevy；App bundle 模板保留 | 当前无 CI/release 产物；恢复后验证签名、权限和安装运行 |
| Android | Compose、Bevy 与 Slint flavor；arm64-v8a、x86_64 | Slint 完整 Lumen 页面已接入现有 Android owner，NativeActivity flavor 和双 ABI Rust 构建入口已进入源码；b328 已产出 9 个 debug APK，b329 GMD 三 flavor 交互测试全过（Compose 9/9、Bevy 8/8、Slint 8/8）；release APK、真机触摸/权限/真实 VPN 流量仍待验证。Core owner 源码现按 revisioned active-profile reference dispatch Mihomo 或 sing-box：Android sing-box 已接通 managed ABI/version 的 Core lifecycle 与 typed version-management owner operations；app UI 版本安装/激活入口和 running runtime operations 仍未接入。Core/Android 受影响包 nextest run `cc3c0959-7e30-467e-a1a5-15eca68fca48` 为 2673 passed、6 skipped；隔离 `:core-host-tests:test --rerun-tasks` 为 52/52。这些 Rust/JVM 结果不证明 Android target、APK 或真机 child 行为。既有 host 与 Compose/Bevy 证据如下，均不代替 Slint 验收：先前完整 workspace nextest `272d97ba-6521-4a54-9ebb-ccfd66eb37f8` 对应更早源码，不作本轮整体验收。本轮 host 证据：最近一次完整受影响包 nextest 2344/2344（run `f09bcff7-5913-48d1-a547-9cd9957fff62`），早于当前连接速率状态 enum 迁移；当前源码 `cargo check` 通过。后续 nextest run `016f2f7c-6319-41b9-b466-cbfc71626696` 开始 2971 项，最后可见 2517 项通过后被中断，未获最终摘要、不计为通过；当前 Clippy 与结构门待复跑。Android driver 12/12（run `6d119b50-92da-46c0-8965-f8c264583074`）及 driver Clippy 属于此前源码；以上均不是 APK/设备证据。当前锁定 Android target Cargo tree 与 `android-bevy-driver-dependency-guard.py` 均确认 driver 不含 `infiltrator-application`、`infiltrator-android`、`infiltrator-composition`、`mihomo-api` 或 `infiltrator-platform`；此静态闭包结果不证明最终 `.so`/APK ELF。aarch64 本机交叉 `cargo check` 已通过（NDK 30.0.16248370；`infiltrator-android` 的 `aarch64-linux-android` target），最终 ELF 符号仍待 APK 构建核验（BANDROID-041.4.2）。现有 x86_64 API 36 模拟器 APK 绑定旧源码 SHA，只证明 Compose 冷启动、Core-only 启动与 API readback、Profiles 切页、通知权限拒绝及 VPN consent Cancel；b328/b329 已重建 9 个 debug APK 并跑通 GMD 三 flavor，但 release 签名与真机仍 OPEN。VPN lifecycle 五类静态复核缺口由 BANDROID-042 逐项登记，修复与设备证据完成前不可宣称已修复。Geo Globe 0/0 旧占位已失效：`REL-0777` 的 typed geo 快照在无 operator 文件时发布 `Unsupported`。ARM64 真机、真实 VPN 流量、Binder death/rebind、后台行为与 Compose 长列表/IME 证据仍 OPEN |
| iOS | Rust host seam | **0.70 正式裁决：不交付产品载体**；没有 Apple target 构建、应用包或 NetworkExtension 交付；见上方裁决 |

<!-- platform-evidence:start -->
## 构建-安装-运行证据矩阵（生成）

本节由 `scripts/platform/build-evidence-matrix.py` 从证据登记册 `scripts/platform/evidence/*.json` 生成，登记册是唯一真源；`scripts/quality/platform-evidence-guard.py` 校验本节与登记册逐字一致。

每一格给出状态、证据身份（产物 SHA-256、run id 或命令）与闭合该腿的命令；`Unsupported` 格给出原因与阻塞方。交叉编译检查（`cross_compile`）不能单独证明任何一腿，因此带交叉编译的腿仍是 `Unsupported`。

| 平台 | 构建 | 安装 | 运行 | 目标机 / 设备 | 平台结论 |
| --- | --- | --- | --- | --- | --- |
| Linux desktop | **Proven** · 证据：平台：command:bash scripts/cross-check.sh (aarch64-unknown-linux-gnu)；iced：sha256:d88bb956a8703fbfdb568a183220ec78b06b427591119c3d77164d0d0f15178b；iced：sha256:5c486fcaed893f8db3f2e10654682ba18fd5e8fc2a82a9f19b6f214d8a52abdf；bevy：sha256:d2defd1e6a41d9821e9ada22c0ac773bfcf89b646b7d78f9ac4698b07541ec83；bevy：sha256:70a347348f1b719a53e9b3c518157ac1c6ded722faa36d3063e74be2be279282；slint：sha256:2585ff9af523abbe81dd8043f5bed472356ffcd03bb482cec574fa4874a7cbac；slint：sha256:ca818b2aa733ed061c7b431420b5dd9fffde4c1c01bbc2d78db7139c5c302504 · 命令：`bash packaging/linux/build-linux.sh --product iced --arch x86_64` | **Proven** · 证据：iced：run:20261202T155527Z_7fde75b9c686_dirty_1340744；bevy：run:20261202T155531Z_7fde75b9c686_dirty_1341915；slint：run:20261202T155536Z_7fde75b9c686_dirty_1340743 · 命令：`bash packaging/linux/smoke-install.sh --product iced --deb dist/infiltrator_$(python3 scripts/product_identity.py --get version.name)_amd64.deb --appimage dist/Infiltrator-Linux-x86_64.AppImage` | **Proven** · 证据：iced：run:20261202T155527Z_7fde75b9c686_dirty_1340744；bevy：run:20261202T155531Z_7fde75b9c686_dirty_1341915；slint：run:20261202T155536Z_7fde75b9c686_dirty_1340743 · 命令：`bash packaging/linux/smoke-install.sh --product iced --deb dist/infiltrator_$(python3 scripts/product_identity.py --get version.name)_amd64.deb --appimage dist/Infiltrator-Linux-x86_64.AppImage` | **Unsupported** · 证据：无 · 原因：Linux TUN typed 探针已接入，但当前 uid=1000 的二进制缺少 cap_net_admin,cap_net_bind_service+ep，因此本机只得到 PermissionRequired；真实 TUN 流量接管、真实桌面会话以及 Bevy/Slint 目标行为仍无证据，desktop-smoke 的虚拟合成器/托盘/通知回执不能代证 · 命令：`bash scripts/linux-tun-probe.sh` | Partial |
| Windows desktop | **Unsupported** · 证据：平台：command:bash scripts/cross-check.sh (aarch64-pc-windows-msvc) · 原因：NSIS 安装包只能在 Windows 目标机上构建；该证据属于环境阻塞板的 Windows 腿（APPID-001.4） · 命令：`bash packaging/windows/nsis/build-nsis.sh iced $(python3 scripts/product_identity.py --get version.name) target/x86_64-pc-windows-msvc/release/infiltrator-iced.exe dist/Infiltrator-Setup-x86_64.exe` | **Unsupported** · 证据：无 · 原因：安装包的安装与卸载冒烟必须在 Windows 目标机上执行（GAP-2.1） · 命令：`dist/Infiltrator-Setup-x86_64.exe /S` | **Unsupported** · 证据：无 · 原因：Windows 运行证据缺失：托盘、TUN 接管与系统集成从未在 Windows 上被观察 · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | **Unsupported** · 证据：无 · 原因：本工作站没有接入 Windows 目标机 · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | Unsupported |
| macOS desktop | **Unsupported** · 证据：无 · 原因：Apple CI 暂缓仍然生效：没有 macOS runner、也没有安排 Apple target，当前源码没有 bundle 与 DMG（GAP-2.2） · 命令：`bash packaging/macos/create-dmg.sh dist/Infiltrator-macOS.dmg "dist/Ice.app"` | **Unsupported** · 证据：无 · 原因：没有任何 macOS bundle 在 macOS 机器上被安装过（GAP-2.2） · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | **Unsupported** · 证据：无 · 原因：macOS 运行证据缺失：bundle 从未启动，NetworkExtension 从未被观察 · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | **Unsupported** · 证据：无 · 原因：本工作站没有接入 macOS 目标机，且 Apple CI 暂缓决议仍然生效 · 命令：`python3 scripts/quality/apple-ci-deferral-guard.py` | Unsupported |
| Android | **Unsupported** · 证据：平台：command:bash scripts/android-check.sh (aarch64-linux-android, x86_64-linux-android) · 原因：当前源码没有 release APK：三个 flavor 的 Gradle 构建未对本源码执行，Rust crate 只有交叉编译 · 命令：`cd android && ./gradlew :app:assembleComposeRelease :app:assembleBevyRelease :app:assembleSlintRelease` | **Unsupported** · 证据：无 · 原因：当前源码的 APK 没有在真机或模拟器上安装过（GAP-3.1） · 命令：`adb install -r dist/app-compose-universal-release.apk` | **Unsupported** · 证据：无 · 原因：三个 flavor 的交互截图与行为回执缺失（PARITY-001.4） · 命令：`bash scripts/android-emulator-tests.sh` | **Unsupported** · 证据：无 · 原因：本工作站没有接入 ARM64 真机（BANDROID-041.3.2R.15） · 命令：`bash scripts/blocked/arm64-device-evidence.sh --dry-run` | Unsupported |
| iOS | **Unsupported** · 证据：无 · 原因：仓库只有 iOS 的 Rust host seam：没有 iOS target 构建、没有应用包、没有 NetworkExtension 包（GAP-3.2） · 命令：`cargo build --locked --release --target aarch64-apple-ios` | **Unsupported** · 证据：无 · 原因：没有 iOS 应用包，因此没有任何可安装对象 · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | **Unsupported** · 证据：无 · 原因：iOS 运行证据缺失：host seam 从未在设备上承载过 · 命令：`bash scripts/blocked/foreign-target-evidence.sh --dry-run` | **Unsupported** · 证据：无 · 原因：Apple target 解禁决议与 macOS 工具链都缺失 · 命令：`python3 scripts/quality/apple-ci-deferral-guard.py` | Unsupported |

<!-- platform-evidence:end -->

较早的 Core/Android/sing-box 源码 checkpoint 与 nextest run ID 已移入本地历史归档（不入库）；现行状态以上表为准。

## 专项规则

- **Windows 0.71（`REL-0756`）不交付 WiX/MSI。** [发行工作流](../.github/workflows/release.yml)为 Iced、Bevy、Slint 构建 x86_64 NSIS 安装器和 x86_64/arm64 ZIP；[打包目录](../packaging/windows/nsis/)只有 NSIS 模板，尚无 WiX 工程和 MSI 安装、升级、卸载验证。ZIP 不替代安装器验收。
- 若后续有明确的 MSI 部署需求，先登记维护负责人、适用产品与架构、产物命名和升级策略，再接入复用产品身份登记表的 WiX 构建与签名流程。受控 Windows CI 必须验证安装、跨版本升级、回滚和卸载，并核对与 NSIS 共存或迁移时的安装目录和卸载项，取得回执后方可将 MSI 列为发行产物。
- 逐业务视觉与截图验收（桌面三 UI 的 standard/compact 双视口像素回执、Android 三 flavor 实际交互截图）与「五大平台 × 三大 UI × 59 条业务」的覆盖矩阵，其当前状态与收口条目登记在[现在佛](../todos/CODE_TODO.md) §二/§三；实测 parity 注册表已纳管 Iced、Bevy 与 Slint 三大桌面表面，Android 三 flavor 交互截图取证流已就位。**未取得对应真实像素或交互回执前，不得据本表宣称任何表面已通过视觉验收。**
- 平价覆盖与全端锚点口径：全仓 60 业务 × 3 表面 × 2 层级 = 360/360 单元格已 100% anchored（0 pending，0 missing）；Slint 表面 18 条承载业务交互路径全部落地；Android 三 flavor 交互截图与行为回执已由 `PARITY-001.4` 闭环交付并通过严格验签，现在佛与过去佛全部可推条目已办结归档。
- Android 产品与真机验收见 [Android 文档](../android/docs/README.md)。
- Core 后端和 Mihomo 资产规则见 [CORE_BACKENDS.md](CORE_BACKENDS.md) 与 [UPSTREAM.md](UPSTREAM.md)。
