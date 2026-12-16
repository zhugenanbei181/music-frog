# Android 工程地图

> 层级：L3

`:app` 只有两个可独立安装的产品。版本、包名、显示名和 launcher 统一来自
[产品登记表](../product-identity.properties)，发布版不在 Kotlin 或资源文件中另写一份。

| flavor | 包名 | launcher | Rust 入口 |
| --- | --- | --- | --- |
| NSH / Shell | `com.musicfrog.infiltrator.nsh` | `NshActivity` → `NshView` | `nsh-ui`，复用 [Shell](../crates/infiltrator-nsh/src/lib.rs) 的 `App` |
| Slint / Lumen | `com.musicfrog.infiltrator.slint` | `SlintActivity` → `NativeActivity` | `slint-ui`，复用 [Slint](../crates/infiltrator-slint/README.md) 的 `run_with_host` |

两个入口都继承 `NativeSurfaceActivity`。系统授权、生命周期、通知和 Binder 连接归共享
Kotlin 宿主；`:vpn` 是唯一 Core/VPN owner。UI 退出不代表代理停止。详见
[进程与 IPC 约束](docs/ANDROID_PRODUCT.md) 和 [Rust 宿主](../crates/infiltrator-android/README.md)。

## 从仓库根目录构建

按 [工具链登记表](toolchain.properties) 配置 JDK、SDK、NDK 和对应 Rust targets；
构建 JDK 与 APK 字节码目标分别由 `java.major`、`java.bytecode.target` 指定。生成工具需要
带 `tomllib` 的 Python 3.11+。

```bash
python3 scripts/android-toolchain.py check
cargo fetch --locked
cd android
./gradlew :app:assembleNshDebug :app:assembleSlintDebug
./gradlew :core-host-tests:test :app:testNshDebugUnitTest :app:testSlintDebugUnitTest
./gradlew :app:androidLintGate :app:ktlintCheck :app:detekt
```

APK 分别位于 `app/build/outputs/apk/{nsh,slint}/debug/`，按 arm64-v8a、x86_64 和
universal 输出。可单独执行 `:app:generateNshDebugNshRuntime` 验证 NSH Java 源生成。
使用 `--offline` 时，只接受已缓存、SHA-256 与根 `Cargo.lock` 一致的
`nsh-platform-android` crate；联网构建缺少缓存时从 crates.io 获取同一精确版本。
[生成器](prepare_nsh_runtime.py) 只提取该包的 Java peers，去掉独立 `libnsh.so` 装载，
由 `MihomoApplication` 在每个进程装载同一 `libinfiltrator_android.so`。

`cargoBuild` 只生成共享 UniFFI 绑定；两个 `merge*JniLibFolders` 任务按 flavor 构建
互斥的 Rust bridge，检查 JNI 导出后分 ABI 装入各自源集。共享源集只从构建目录读取
已校验的 Mihomo 资源，不使用旧 checkout 遗留的 `src/main/jniLibs`。
Android 内核选择仍由宿主能力决定；新增桌面内核不自动获得 Android VPN 支持。

## 验收

构建后回到仓库根目录运行 APK 检查，独立验证 universal 与两个 ABI split：

```bash
python3 scripts/android/verify-debug-apks.py --sdk "$ANDROID_HOME" > android-apk-verification.json
```

报告含签名校验、包名、launcher、`:vpn` 服务权限、APK SHA-256、每个 ABI 的 ELF 指令架构、Rust 入口、
锁定 Mihomo 的摘要与 16 KiB 段对齐。可用 `--flavor nsh` 或 `--flavor slint` 验证单个产品；
`--require-16k` 把未满足 16 KiB 要求变成失败。报告是静态包证据，不调用 adb，也不证明启动或流量。
仅有 ARM64 APK 的独立复跑和实测摘要见 [NSH ARM64 包验收](docs/NSH_ARM64_VALIDATION.md)。

从仓库根目录运行 `bash scripts/android-emulator-tests.sh`。另见
[离线交互取证](../scripts/android/README.md)。JVM 适配层测试和源码门禁不证明 APK 已安装、
真机 VPN 已连接、输入法可用或后台恢复已验收。两种产品均须保留独立的 APK 与设备证据。
