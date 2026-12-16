# NSH ARM64 Android 包验收

> 层级：L3

## 后端候选复验

同一锁定工具链已在隔离检出离线复跑 [§b8c72acd544b6b49d65f6fea03e452965e374f1a§](https://github.com/zhugenanbei181/music-frog/commit/b8c72acd544b6b49d65f6fea03e452965e374f1a)。Rust 原生库单任务构建，Gradle 离线封包，独立从最终 APK 重验签名与 ELF，不用旧包替代。

| 项目 | 固定候选观测 |
| --- | --- |
| 产物 | §app-nsh-arm64-v8a-debug.apk§，86,275,672 字节，仅 §arm64-v8a§，身份和版本同下方基线 |
| APK SHA-256 | §dbc8a2702627b5d5c31c0db7b6b31ca8f04b47ad821c08cd789063586f3da092§ |
| 包内 Rust bridge SHA-256 | §fccdc382cbab05056aa686621406738a37163e1c0c0788de08a5ee6f6e17aa9a§ |
| 验证 | 临时 Debug v2 签名有效；DEX 与 Manifest 匹配 NSH，3 个 AArch64 ELF 的 LOAD 最小对齐皆为 16,384，JNI 导出及锁定 Mihomo 字节通过 |

[复验收据](../../docs/evidence/backend-080.json)记录 SDK、签名指纹、ELF 和日志摘要。仅为 debug 包的静态检查：未上传、安装、启动或验证 VPN，也没有 x86_64、universal 或 Slint 包验收。

## 基线实测记录

2026-12-16 UTC，冻结输入 `ad88600236effc16eef35dad50a502cc9b194a9e`。正式 SDK `37.2`、Build Tools `37.0.0`、NDK `30.0.16248370`，Rust `1.100.1`。

| 项目 | 观测 |
| --- | --- |
| 产物 | `app-nsh-arm64-v8a-debug.apk`，86,278,664 字节，仅 `arm64-v8a` |
| 身份 | `com.musicfrog.infiltrator.nsh`，`0.80.0`，versionCode `50352128`，minSdk 29 |
| APK SHA-256 | `80210592dbdc5020cfc713dfb8c84f96ee1259784dc17178bd065af81cbe6bda` |
| 签名及宿主 | 临时 Android Debug 证书，APK v2 验证通过；只有 NSH launcher，控制服务与 VPN 服务均在私有 `:vpn`，VPN 服务保留系统绑定权限 |
| 调试证书 SHA-256 | `7137c17cb86490fac12b78343c22e1bd5a4ec0e353c075a9f00c9a026fff2f2f` |
| ELF | `libinfiltrator_android.so`、`libjnidispatch.so`、`libmihomo.so` 均为 AArch64，LOAD 段支持 16 KiB 对齐；NSH JNI 导出与锁定 Mihomo 摘要均通过 |
| 包内 Rust bridge SHA-256 | `b0cebf7759cea75fc6b1a394d442938584b190d0ed6bcd3134e043108ed27d8f` |

这是本地调试包的静态证据，不是发行 ABI、设备安装或 VPN 流量验收。没有运行界面、连接设备或发布 APK。
Manifest 要求提取原生库，Mihomo ELF 的解释器为 `/system/bin/linker64`。包检查不代表 Android 已实际加载这些库。
没有构建 Slint 的移动 APK；未把 x86_64 的 `cargo check` 当作包证据。重建会使用本次运行的调试证书，APK 摘要无需与上表相同。

## 复跑（已配置锁定 SDK、Cargo 和 Gradle 缓存的 Linux 构建主机）

从所选固定 SHA 的干净检出执行。单 ABI 构建先串行链接正式 `nsh-ui` 原生库，再用 Gradle 打包；
略过 Gradle 中会再次构建两个 ABI 的任务。在实测中，UniFFI 绑定已从相同输入生成并核对字节，封包时也没有重跑宿主绑定任务。
以下命令保留正常的 `cargoBuild` 绑定任务即可从干净检出复跑。

```bash
python3 scripts/android-toolchain.py check

ndk="$ANDROID_HOME/ndk/$(python3 scripts/android-toolchain.py get android.ndk.version)"
llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
target=aarch64-linux-android
export CARGO_TARGET_DIR="$PWD/target/nsh-arm64"
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$llvm/aarch64-linux-android21-clang"
export CC_aarch64_linux_android="$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
export AR_aarch64_linux_android="$llvm/llvm-ar"

CARGO_PROFILE_RELEASE_OPT_LEVEL=0 CARGO_PROFILE_RELEASE_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo build --locked --offline --lib --release --target "$target" -p infiltrator-android --features nsh-ui --jobs 1

host=android/app/src/nsh/jniLibs/arm64-v8a/libinfiltrator_android.so
mkdir -p "$(dirname "$host")"
"$llvm/llvm-strip" --strip-unneeded -o "$host" "$CARGO_TARGET_DIR/$target/release/libinfiltrator_android.so"
python3 scripts/quality/android-so-combination-guard.py --flavor nsh --host-library "$host" --nm "$llvm/llvm-nm"

export ANDROID_USER_HOME="$(mktemp -d)"
(
  cd android
  CARGO_BUILD_JOBS=1 ./gradlew --offline --no-daemon --max-workers=1 \
    -Pandroid.builder.sdkDownload=false \
    -Pandroid.injected.build.abi=arm64-v8a -Pandroid.buildOnlyTargetAbi=true \
    :app:assembleNshDebug -x :app:buildNshAndroidRust
)
```

AGP 9.5.3 的单 ABI 输出位于 `android/app/build/intermediates/apk/nsh/debug/`。
用同一仓库的包验证器检查最终 ZIP、签名、已合并的 Manifest、DEX 和实际 ELF；不要用中间产物代替。

在含单包验证入口的 0.80 检出中，指向刚打包的 APK；若打包和验包在不同检出，把路径换成对应的绝对路径：

```bash
python3 scripts/android/verify-debug-apks.py --sdk "$ANDROID_HOME" \
  --apk android/app/build/intermediates/apk/nsh/debug/app-nsh-arm64-v8a-debug.apk \
  --flavor nsh --abi arm64-v8a --require-16k
```

不带 `--apk` 的默认模式仍要求两个 ABI split 及 universal 全部存在且一致。单包验收不代替矩阵验收。
