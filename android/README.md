# Android 工程地图

> 层级：L3

`:app` 提供 Compose、Bevy 与 Slint 三种 flavor；共享 Kotlin host 和 VPN/control service 位于 `app/src/main`。Bevy launcher 位于 `app/src/bevy`，NativeActivity Gradle module 位于 `bevy-host`；Slint launcher 位于 `app/src/slint`。

Rust Android owner 与 UniFFI 接口见 [infiltrator-android](../crates/infiltrator-android/README.md)；Bevy driver 见 [driver README](bevy-host/driver/README.md)。本地产品章程见 [docs/README.md](docs/README.md)。

Android 构建共享版本登记于 [toolchain.properties](toolchain.properties)：Gradle app/Bevy host/JVM harness、tag-only CI、模拟器脚本和 Bevy 诊断构建从同一组 SDK/NDK/JDK pins 读取。Gradle wrapper 与 Rust 版本分别以 `gradle/wrapper/gradle-wrapper.properties` 和根 `rust-toolchain.toml` 为唯一来源。本机运行 Android 构建前执行 `python3 scripts/android-toolchain.py check`；它会核对 JDK、Gradle wrapper、SDK/command-line tools、NDK revision 与 Rust toolchain。

当前配套最新组合为 AGP **9.5.3**、Kotlin Gradle Plugin **2.5.0**、Gradle **9.9.3**、**构建 JDK 21**（Temurin 21.0.13.1+2）、**NDK 30.0.16248370 / Command-line Tools 24.0**（`17093898`）、**compileSdk 37.2**（extension 24）与 **APK 字节码档 17**；GMD 模拟器钉 **37.4.2**。两个 Java 事实是分开的键：`java.major` 决定跑 Gradle/AGP/Kotlin/Ktlint/Detekt/JVM 测试的 JDK，`java.bytecode.target` 决定写进 APK 的语言与字节码级别；`scripts/android-toolchain.py` 同时钉住两者（含 `java.bytecode.target ≤ java.major`、bootstrap URL/目录/版本必须与 `java.major` 同一 LTS，且 bootstrap archive 的 SHA-256 必须是 64 位小写十六进制），任何一侧单独漂移即失败。Kotlin 官方 fully-supported 矩阵把 KGP 2.4.20–2.4.21 的上限写成 Gradle 9.7.0 / AGP 9.3.1；KGP 2.5.0 已稳定发布，本仓按配套最新线取 **AGP 9.5.3 + Gradle 9.9.3 + KGP 2.5.0**——AGP 9.5 要求 Gradle ≥ 9.6.0 并支持 API 37，因此 compileSdk 37.2 与该组合匹配。真实仓库实测：三 flavor AAR metadata、Compose androidTest metadata 与 `:core-host-tests:test` 全绿（2026-12-02）。[Kotlin Gradle compatibility](https://kotlinlang.org/docs/gradle-configure-project.html)、[AGP 9.5 release notes](https://developer.android.com/build/releases/agp-9-5-0-release-notes)、[Gradle 9.9.3 release notes](https://docs.gradle.org/9.9.3/release-notes.html)。

**为什么不是最新 LTS JDK 25**：Gradle 9.9 自 9.1.0 起支持在 JDK 25 上运行，AGP 9.5 只设 17 下限，因此本仓构建链唯一不支持 25 的环节是 **Detekt**：最新已发布版本 1.23.8 在 JDK 25 运行时以 `IllegalArgumentException: 25.0.5` 直接崩溃（其内置 IntelliJ `JavaVersion.parse` 无法解析 25 版本串，上游缺陷 detekt/detekt#8980 至今未发版修复；2.0 线仅有未发布的 beta，且 Gradle 插件仓库解析不到该坐标）。实测结论：`JAVA_HOME=JDK 25` 时 `:app:detekt` 必挂，`:app:ktlintCheck`、`:app:testComposeDebugUnitTest` 与 `:app:assembleComposeDebug` 均可通过；同一组合在 JDK 21 上全绿。因此 25 是本仓**上游依赖阻塞**项而非本地可改项，登记在 `scripts/blocked/README.md`（解锁条件是 Detekt 发布支持 JDK 25 的版本，届时只改 `java.major` 与 bootstrap 四键，字节码档不受影响）。

Detekt 的字节码档必须显式钉住：1.23.8 默认把 `--jvm-target` 取为「运行 Gradle 的 JDK」，一旦构建 JDK 与字节码档分离就会静默跟着漂（JDK 25 时直接把 25 传给只支持到 22 的 Detekt）。`android/app/build.gradle.kts` 里 `tasks.withType<Detekt> { jvmTarget = java.bytecode.target }` 把分析级别钉回真实编译级别。

### Gradle 10 兼容性（REL-0770）

配套最新线本身并不等于 Gradle 10 就绪：`./gradlew :app:tasks --warning-mode all` 会逐条打印弃用来源，本仓把它拆成两类，两类各由一个入口收口。

**本仓可修（已修）**：Gradle 10 移除全部 Kotlin DSL 属性委托。`android/core-host-tests/build.gradle.kts` 曾用 `val androidXCoreKtx: Configuration by configurations.creating { … }`，现已改为显式 API `configurations.create("androidXCoreKtx") { … }`（配置名仍是属性名，与委托推断的结果一致）。`android/build.gradle.kts`、`android/app/build.gradle.kts`、`android/bevy-host/build.gradle.kts`、`android/core-host-tests/build.gradle.kts` 现在都不再使用任何被 Gradle 10 或 11 移除的 API。

**上游 paired pin（本地不可修）**：Detekt 1.23.8 在插件内部调用 `ReportingExtension.file(String)`（Gradle 10 移除）与 `Configuration.setVisible(boolean)`（Gradle 11 移除）。两处调用都在插件里，本仓既不能 vendor 也不能 patch；修复只存在于 detekt 的 `main` 分支，该分支只以未发布的 `dev.detekt` 2.0 alpha 线分发（插件 ID 变更），而 alpha 不进入发布工具链，故本仓仍取最新稳定线。解除条件登记在根仓库的上游依赖升级台账与 `scripts/android-toolchain.py` 的 `REVIEWED_DETEKT_GRADLE_DEPRECATIONS`；Detekt 版本一旦上调，守卫即要求重新复核它的弃用面。

**判定入口**：`python3 scripts/android-toolchain.py gradle-deprecations` 跑真实构建（`:app:tasks`、`:bevy-host:tasks`、`:core-host-tests:tasks`，`--warning-mode all --stacktrace`）并按栈帧归因——落在 `build.gradle.kts` 帧上即本仓债务（直接失败），落在 `io.gitlab.arturbosch.detekt` 帧上即已复核的上游 paired pin，无法归因的同样失败。`python3 scripts/android-toolchain.py check` 另外静态核对本仓四个 Gradle 脚本不触碰被移除的 API，`python3 scripts/android-toolchain.py self-test` 用植入的正负例证明该读器会咬人。实测回执（2026-12-02，本机 Temurin JDK 21、AGP 9.5.3 / KGP 2.5.0 / Gradle 9.9.3 / compileSdk 37.2）：`--warning-mode all` 只剩 Detekt 的两条上游 paired pin，无本仓可修弃用项。

### Android Lint 已启用（BANDROID-044.1）

上述 tuple 在本机（Temurin JDK 21.0.13.1+2、Gradle 9.7.0、AGP 9.3.1、KGP 2.4.21）**不再复现** 9.3 系列的 JDK 17 Lint crash：`./gradlew :app:lintComposeDebug` 正常完成并产出分项报告，`:app:lintSlintDebug` 同样通过。该次取证发生在 9.7.0 / 9.3.1 上；升到最新配套线 9.9.3 / 9.5.3 / 2.5.0 后，三 flavor AAR metadata、Compose androidTest metadata 与 `:core-host-tests:test` 已复跑全绿，但 `:app:androidLintGate` 与三 flavor release 尚未在该 tuple 上重跑（见下方诚实边界与 `REL-0719`）。因此 Android Lint 已按 README 原定的「有独立行为证据后再推进」条件启用：

- `:app:lint` 关闭 `abortOnError`、开启 `warningsAsErrors`、`checkDependencies = true`，`baseline = null`（模块内不得存在 `lint-baseline.xml`）；
- Compose / Bevy / Slint 三个 Debug 变体的 Lint task 由 `:app:androidLintGate` 统一注册；
- 仅有的静默项登记在 `android/app/lint.xml`，每条都写明理由，并由 `scripts/quality/android-architecture-redline-guard.py` 固定该清单（新增未登记的静默项即失败）；
- ktlint（IntelliJ official style，140 列）与 Detekt（`android/config/detekt/detekt.yml`）同批接入，三者均无 baseline、无文件级 suppression、无抬高阈值；本机入口为 `scripts/quality/android-quality-gates.sh`，已并入 `scripts/android-check.sh`。

## :app flavors

`:app` packages the Compose, Bevy, and Slint product flavors. `src/main` owns shared Android services, permissions and manifest declarations; `src/compose`, `src/bevy` and `src/slint` own flavor-specific launchers and resources. The Bevy NativeActivity driver comes from `:bevy-host`. Product identity comes from the root workspace version and `product-identity.properties`. Keep Kotlin as the Android lifecycle/IPC/UI adapter; Rust ownership and cross-process rules are in [BEVY_ANDROID_PRODUCT.md](docs/BEVY_ANDROID_PRODUCT.md).

## bevy-host module

Gradle module 为 Bevy flavor 打包 NativeActivity 与 Rust driver；Compose flavor 不带该 driver。两种 flavor 共用 `:app` 的 VPN/control host，本目录的构建由 `android/app` Gradle 变体驱动。driver entry 行为与 lockfile 约定见 [driver README](bevy-host/driver/README.md)；依赖闭包边界与迁移状态见 [Android 产品章程](docs/BEVY_ANDROID_PRODUCT.md)。

## Android UI 与移动壳架构（FLPARITY-046 / FLPARITY-005）

- **首页仪表盘信息层级对标**：Compose 仪表盘由 `OverviewScreen.kt` 与 `OverviewCards.kt` 模块化解耦，首屏高度聚焦 Hero VPN 控制卡与实时上下行流量指标；Core 运行时异常条件式警报（STOPPED/FAILED 状态置顶提醒并提供一键恢复与重启操作，RUNNING 正常状态不挤占首屏垂直高度）；日志预览卡片精简并提供一键跳转完整日志页通道，适配紧凑竖屏与宽屏自适应双列布局。
- **移动端导航与访问控制状态条**：一级导航（Overview, Profiles, Proxies, Settings, Sync）与二级目的地（Routing, Tun, Dns, FakeIp, Rules, Connections, Logs, About）全面打通；`AppRoutingScreen` 底部接入持久访问控制状态条，动态显示已选应用数与开关；TV / D-pad 返回栈严格聚焦主 Overview 仪表盘。
