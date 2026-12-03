# 上游依赖升级

> 层级：L2

版本只以对应清单为准：Rust 工具链用 `rust-toolchain.toml`，Rust 依赖用 `Cargo.toml` / `Cargo.lock`，Mihomo 资产用 `packaging/mihomo-assets.json`，Android 工具链用 Gradle 配置，AndroidX/Maven 版本用 `android/gradle/libs.versions.toml`。本文不复制版本号或维护依赖清单；逐项 `declared` / `lock` / `latest_reviewed` 与例外由 `scripts/quality/dependency_freshness_ledger.json` 发布。

升级前核对上游变更和平台影响；更新锁定来源后，运行受影响的质量门、行为测试与打包验证，并检查许可证、摘要和回滚路径。Core 版本变更还须用锁定的真实二进制执行 [Mihomo smoke](../scripts/core-backend-smoke-mihomo.sh)。

一次聚焦一个依赖族。工具链或 UI 框架的大版本升级独立评审；未取得对应平台和产物证据时，不写成已验证。平台状态以 [PLATFORM_MATRIX.md](PLATFORM_MATRIX.md) 为准。

## 配套最新而非绝对最新

以下依赖不能单独越过上游框架的 paired pin。它们保留在 freshness allowlist 中，每项都有 owner、复核日期与解除条件；出现新稳定版时先升级上游框架，或证明新组合仍在官方支持矩阵内。

| 依赖族 | paired owner | 解除条件 |
| --- | --- | --- |
| `accesskit` | Bevy 的 `bevy_a11y` 精确 pin | Bevy 升级并把 `AccessibilityNode` 的 `Node` 类型迁到同一 accesskit 版本 |
| `wgpu` / `naga` | Iced renderer closure | Iced 升级到使用新 wgpu/naga 的版本；Bevy 侧的 wgpu 30 栈不能反填 Iced |
| ICU | Boa 的 `~2.3` 兼容窗口 | Boa 发布使用 ICU 2.4 的稳定版，或显式证明兼容 |
| `matchit` | axum 0.8 的传递 pin | axum 跨 minor 升级并重新评审路由行为 |
| Gradle / AGP / KGP | KGP 官方完整支持矩阵 | **本轮已解除**：KGP 2.5.0 稳定版已发布，本仓取 AGP 9.5.3 / Gradle 9.9.3 / KGP 2.5.0 配套线并通过三 flavor AAR metadata 与 `:core-host-tests:test`；后续仅在官方矩阵再断档时重新登记 |
| Detekt | 最新稳定线 | 2.0 稳定且通过 JDK 25 运行；alpha 不进入发布工具链 |
| Gradle 10 弃用面（Detekt 插件内部） | Detekt 插件自带的 Gradle 兼容层 | Detekt 发布一个同时改用 `ReportingExtension.baseDirectory`（取代 `ReportingExtension.file(String)`）并把 `Configuration.setVisible` 置于 Gradle 版本守卫之后的版本；两项修复目前只存在于 detekt 的 `main` 分支，该分支只以未发布的 `dev.detekt` 2.0 alpha 线分发（插件 ID 变更），alpha 不进入发布工具链，故本仓仍取最新稳定线，解除条件与复核记录见 [Android 工程地图](../android/README.md) 与 `scripts/android-toolchain.py` 的 `REVIEWED_DETEKT_GRADLE_DEPRECATIONS` |

Freshness guard 覆盖八个来源：workspace 全部成员的直接 crates.io 依赖、独立 Android driver、两份 Lumen 工具锁、CI 的 Python/action pin、宿主 `cargo install` 工具与 Zig、随产品分发的 Mihomo/sing-box 二进制版本、AppImage/NSIS 打包工具、Android 工具链与 AndroidX 版本目录。任何新来源、版本目录键或直接依赖若未入账，门禁直接失败。

Gradle 弃用面不是 freshness 问题，因此不进上表的 freshness allowlist：它由「本仓自有 Gradle 脚本不得使用被移除的 API」与「插件自带的弃用项登记为上游 paired pin」两条腿收口，判定入口是 `scripts/android-toolchain.py`（`check` 跑源码腿，`gradle-deprecations` 跑真实构建腿）。上游插件的弃用项不得在本仓打补丁或 vendor 绕过，只能等上游发布解除。

## 精确版本不是拒绝升级

`Cargo.toml` 中少数 `=x.y.z` 与 `rust-toolchain.toml` 的通道是**配套事实**，不是「永远停在旧版」：

- `zhuge-ui-*` 四个共享包按一次发布的产品级源码修订整体对齐；只改其中一个会让
  `zhuge-ui-core` 与两个 toolkit kit 的契约代次错位。
- Slint 的 Android activity 后端与 renderer feature closure 属于原生产品 ABI；Bevy
  的 `accesskit` 共享 `Node` 类型由 `bevy_a11y` 精确 pin。两者都必须与上游框架同窗
  升级并重跑目标产物，不能把传递依赖单独拔高。
- `Cargo.lock` 是构建可复现性的锁，不是版本上限；freshness guard 逐项比较
  `declared`、`lock` 与 `latest_reviewed`，当前实现没有把「lock 里是旧版」伪装成
  「已是最新」。

因此升级动作是「消费上游 release、走配套版本、重采依赖它的产物证据」，而不是把
`=` 删掉后让下一次构建随机漂移。若某个 `=` 既非 ABI 也非不可变发布身份，应新立依赖
任务把它改为 caret 并让 freshness ledger 记录迁移，不允许无证据地批量解锁。

### 本轮复核（2026-12-03）

`cargo update --dry-run` 锁定 **0 个包**。`--verbose` 列出的 18 个「behind latest」
全部是上游配套事实，而不是本仓忘了升级：

- `accesskit 0.24.1`（最新 0.25.2）：Bevy `0.20.1` 的 `bevy_a11y` 精确 pin；
- `wgpu 27.0.1` / `naga 27.0.3`（最新 30.0.2）：Iced `0.14` renderer closure；
- `icu_* 2.3.0`（最新 2.4.0）：Boa `0.22` 的 `~2.3` 兼容窗口；
- `matchit 0.8.4`（最新 0.9.2）：axum `0.8` 的传递 pin；
- `crypto-common 0.1.6`（最新 0.1.7）：强行精确升级会把 `generic-array` 从
  `0.14.9` 回退到 `0.14.7`，属于反向降级，不采纳。

`zhuge-ui-*`（`0.1.19` / `0.1.2` / `0.3.0` / `0.4.2`）、`slint 1.19.1` 与
`bevy 0.20.1` 已是 crates.io 当前 stable 最大值。升级动作应当是升级对应的
paired owner 并重跑目标产物，而不是单独拔高传递依赖。

**2026-12-03 b328 追加**：Android Lint 的 `GradleDependency` 报出 Compose BOM
`2026.11.01 → 2026.12.00`，已升级并由三 flavor debug 组装 + `:app:androidLintGate`
复跑全绿。随 BOM 进来的 material3 `1.5.0` 把 `ExposedDropdownMenuBoxScope` 的
**短重载**（带默认参数）标成 `DeprecationLevel::HIDDEN`（"Maintained for binary
compatibility"），可见重载要求显式传入 `modifier/scrollState/matchAnchorWidth/
shape/containerColor/tonalElevation/shadowElevation/border`。本仓 `AppRoutingScreen.kt`
改用同文件内可见的 `DropdownMenu` + `Modifier.exposedDropdownSize()`，语义等价
（同框宽、同锚点、同关闭行为）。这类“上游隐藏旧签名”的变更只能随框架升级一起修，
不能在本仓 vendor 或 `[patch]` 绕过。

**2026-12-03 b329 追加**：`cargo update` 实测仍有 10 个同 semver 线 patch 可升
（`android_system_properties`、`anstream`、`anstyle` 四件、`colorchoice`、`futures-lite`、
`muda`、`parlance`），已全部写入 lock；`tray-icon` 从 0.27 升到 0.28.0（与 `muda 0.22.1`
配套，Windows target `cargo check` 通过），Compose BOM 与 freshness ledger 同步到 `2026.12.00`。
仓内剩下的 `=` 精确 pin 只覆盖原生 ABI/UI 框架同窗版本（Slint、Bevy、`zhuge-ui-*`、
`syn`、Lumen `resvg`），它们当前都是上游 stable 最新；`=` 不是“拒绝升级”，而是要求升级时
同时重编产品、重采像素并更新 freshness 证据。其余依赖一律 caret，可被 `cargo update` 吸收。
若未来出现新的同线 patch，`cargo update --dry-run` 必须为 0；paired pin（accesskit→Bevy、
wgpu/naga→Iced、ICU→Boa、matchit→axum、crypto-common→generic-array）只能随上游 owner 一起动。

## Zig 的边界

Zig 只在发布构建中作为 `cargo-zigbuild` 的编译器驱动，用来生成面向 Linux
`x86_64-unknown-linux-gnu.2.17` / ARM64 的产物，并确认最低 glibc 符号版本；它**不进入**
产品运行时、不作为引擎、也不替代 Rust 工具链。当前没有维护 glibc 2.17 sysroot 的旧发行版
runner，因此去掉 Zig 的条件是：提供等价的 GCC/Clang sysroot 或原生产物机，保持
`readelf -W --version-info` 的最大 `GLIBC_*` 检查，并让 x86_64 与 ARM64 三个产品都通过
同一目标系统安装/运行冒烟。条件未满足前不能把 Zig 删除后留下不可验证的发布腿。
普通开发、测试、Android 构建和本机 Linux 原生构建都不需要 Zig；它只服务
“在较新宿主上产出 glibc 2.17 兼容包”这一条发布腿。若改用旧 glibc 容器/旧发行版 runner
或原生产物机，并保留同样的 `readelf` 与安装冒烟，就可以删除 Zig。

仓库不为 Zig 增加 `[patch]`，也没有 Cargo `vendor` 源替换；`vendor/` 里若存在 Mihomo
分发资产，它们是按 SHA-256 锁定的运行时资产，不是 crates.io 依赖的替代源码。
