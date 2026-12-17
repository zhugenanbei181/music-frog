# 0.80 非图形验收记录

> 层级：L2

本阶段只处理共享应用、内核、CLI、平台宿主和包验证，不更新图形端。补上了无作用域调用对 VPN 等系统级命令的拒绝、iOS 未接原生 owner 时的真实失败返回，以及 Linux 低层打包入口的 ELF 前置门。命令与结果必须绑定完整 SHA；本地输出不算 GitHub CI，不把构建、模拟授权或结构检查当作系统 VPN 生效。没有改动发布触发器，也不需要为复跑创建 tag。

## 复跑

在干净检出的 0.80 候选提交运行，环境应已有锁定依赖与 nextest：

```sh
CANDIDATE_SHA="$(git rev-parse HEAD)"
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA"
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA" --suite application --suite ios-host
# 仅在专用的只含回环网卡的 Linux 验证环境内使用官方锁定可执行文件：
python3 -B scripts/verify-backend-080.py --sha "$CANDIDATE_SHA" --suite native --concord-binary /absolute/path/to/concord
```

脚本不会启动任何 GUI 或读取在用配置；不继承显示、会话总线、代理或凭据变量。Cargo 使用锁定依赖且禁止联网，测试使用隔离 HOME 与 MIHOMO_HOME。真实 Concord 测试只有显式提供可执行文件才运行，相关测试分别做资产校验、隔离配置和回环连接。`target/verify-080-backend/` 的 `result.json` 记录命令、退出码、日志摘要、源码树和资产摘要，缺测试或任何步骤失败均不会得到通过结论。

## 本轮固定 SHA

验证源码：[§b8c72acd544b6b49d65f6fea03e452965e374f1a§](https://github.com/zhugenanbei181/music-frog/commit/b8c72acd544b6b49d65f6fea03e452965e374f1a)，源码树 §e66b34dbb3ad9cb45ec1149473b791b59d05ffca§。下表是 Linux GNU x86_64 隔离主机上的实测，[机器可读收据](evidence/backend-080.json)保留源码、测试命令、运行 ID 和日志摘要。它不是 GitHub CI、设备或发版认证。

| 项目 | 固定 SHA 结果 | 本地运行 ID |
| --- | --- | --- |
| 离线无图形矩阵 | 1,991/1,991 通过，默认跳过 11 项。共享应用 736，desktop owner 316，composition 77，CLI 84，iOS 纯宿主 8，Concord 单元 5，两套契约共 765 | §7096ccd3-9457-4cef-842e-87771520f311§ |
| Concord 原生 driver | 1/1，实跑回环 SOCKS5、版本拒绝、端口和会话清理 | §668c17b0-6776-4240-a69e-3a5fc19370c2§ |
| Concord 共享桌面 owner | 1/1，独立产品会话的真实端口/所有权检查，不开窗口 | §fcae74e2-db34-4ace-986d-c159f0edf6f6§ |
| Concord 实际 CLI | 4/4，真实 §-t§；坏配置或篡改资产不改变活动引用，同名配置按内核隔离 | §2b0bad00-1659-4562-8b88-5cc5a8b2caef§ |
| Python 结构和封包门 | 51/51；Shell 语法、ELF 自检、文档及测试政策通过 | 见收据 |
| Deb / AppImage 真实拒绝 | 2 个旧基线调试包 × 2 个低层封包入口全部以状态 1 拒绝；未执行产品二进制、创建 staging、下载或生成包 | 见收据中输入摘要 |
| NSH ARM64 Android Debug | 同一候选离线重新链接、出包并独立复验，通过 debug 签名、JNI、锁定 Mihomo 和 3 个 AArch64 ELF 的 16 KiB LOAD 检查。仅包证据，未安装或运行 | [固定包摘要及复跑](../android/docs/NSH_ARM64_VALIDATION.md) |

共享应用两条新增 owner 回归同时覆盖：无 scope 的 VPN 同意查询在读取平台端口之前就被拒绝；合法的本地命令返回保真的 typed 回执，关闭后不再接收。既有授权读取只模拟平台端口，未调用 Android 系统授权、撤回或 TUN。iOS 纯宿主通过不表示有可用的 iOS VPN。

## 上轮固定源实测

下列本地结果与源码冻结点 `ad88600236effc16eef35dad50a502cc9b194a9e` 绑定；附加回归与修复的验证另登记，不把上一棵源码树的产物改贴标签。

- **共享应用**：全量 734/734 通过。包括通过当前 Core scope 读取 Android VPN 同意、过期 scope 拒绝、无端口返回不可用，以及准备/回滚语义。此层没有要求或触发真实系统授权、TUN 或停止现用 VPN。
- **Linux Concord**：正式独立资产 v0.1.0+3，Linux GNU x86_64 文件 SHA-256 为 `37e26a3c11c7ab8f7a0696561b5fca315f954bd4b8595209df9173caf75c740b`。基线单元 5/5、真实回环 1/1。本机受控执行 `-t` 可接受正确配置并拒绝错误类型；实际 CLI 切换同名 Mihomo、Concord 分仓成功，失败导入未改变已生效引用。没有访问公网节点、打开图形界面或修改机器代理。
- **Android 包（非设备）**：正式 SDK 37.2、NDK r30 下 NSH 两 ABI 通过编译检查，Kotlin、Java、DEX 与三份合并 Manifest 已检查，宿主 JVM 196/196。固定 SHA 实际只对 ARM64 打出并验收一个 debug APK，体积 `86278664` bytes，SHA-256 `80210592dbdc5020cfc713dfb8c84f96ee1259784dc17178bd065af81cbe6bda`。验过 debug 签名、`arm64-v8a`、3 个 16 KiB LOAD 的 ELF、NSH JNI 与 Mihomo 锁定字节。没有安装、启动、验证真机 VPN、建隧道或发包。x86_64 的编译检查不计作 x86_64 APK。[完整包收据及复跑命令](../android/docs/NSH_ARM64_VALIDATION.md)。
- **Linux 包（非兼容证明）**：两份 GNU amd64 调试 .deb 经非 root 解包。严格门的最高检测条目 GLIBC_2.39 是弱版本需求，两份最高非弱需求都是 GLIBC_2.35，均高于模板 2.17。没有把弱需求说成运行时硬下限，也没有把 debug .deb 当可发行包。当前 GTK4 sysroot 的 GTK/GLib/Pango 已需较新的宿主 glibc（在此环境至少出现 2.38），且隔离 pkg-config 后缺 zlib、shared-mime-info、启动对象和完整 libc sysroot。不能仅靠传递 `.2.17` 证明动态库树兼容；需要锁定工具链与经核验的目标完整依赖，再过 ELF 门和目标运行验收。在此之前不为兼容性降低发布门槛。可在打包前离线执行 §python3 packaging/linux/verify-linux-artifacts.py --arch amd64 --binary /path/to/product§，不会执行该 ELF。

## 范围与宿主前置

| 目标 | 验证与边界 |
| --- | --- |
| Linux GNU x86_64 | 可复跑相同资产的回环、受控读回、CLI 导入及实际 ELF 检查；不把调试包当发行兼容证据 |
| Linux aarch64 | 需要真实 Rust target、对应 C/GTK sysroot、Zig 与 cargo-zigbuild 或等价可复跑方案；当前无已验证目标产物 |
| Windows / macOS | 没有目标机、目标工具链及运行证据；保留平台缺口，不以 Linux 代验 |
| Android | JVM、编译与包属于不同证据层；还需允许安装和复位的 ARM64 测试设备或专用模拟器，才能单独验证系统授权、撤回、TUN、网络切换、后台恢复与实际流量。锁定的 Concord v0.1.0+3 发行版没有预编译 Android 资产；同一上游标签提供 [C ABI cdylib 源清单](https://raw.githubusercontent.com/concord-net/concord/v0.1.0%2B3/bins/android/Cargo.toml) 和 [用 NDK 构建 libconcord.so 的嵌入说明](https://raw.githubusercontent.com/concord-net/concord/v0.1.0%2B3/docs/usage.md)，可供单独评估。MusicFrog 0.80 未集成、不打包也不支持 Android Concord 隧道，未作设备验证 |
| iOS | 纯宿主可验证 Rust/C ABI 的失败语义：无原生 owner 时，旧符号仍保留，启动、停止返回 §-1§，运行状态返回 §0§，不读写/关闭调用方描述符。接入前需真正的 Xcode 宿主及 Packet Tunnel 扩展、允许的签名能力、锁定移动内核、由扩展管理的数据通路与装有相应描述文件的真机；当前不支持产品 VPN |

## 历史界面边界（2026-12-16 非图形冻结点）

本阶段不做新的界面改动、截图或设备交互验收。上一个冻结候选 `ad88600236effc16eef35dad50a502cc9b194a9e` 的两套 Linux 概览窗口曾完成双视口启动检查及原图复跑；不是业务像素认证。其后，Slint 真实侧栏点击 Profiles 的两种视口均曾只显示标题、正文为空，NSH 深色配置搜索占位提示对比度偏低。这两项在该冻结点仍是待复验记录。此后，[Slint 两尺寸真实正文和焦点](evidence/slint-native-navigation-080.json) 与 [NSH 两尺寸原生输入可读性](evidence/nsh-native-import-080.json) 已在各自固定 Linux 源码复验，范围详见 [NSH/Slint 已验路径](NSH_MATURITY_080.md)。这些定向证据不替代正式窗口、设备或发行验收；没有更改 0/120 的正式业务像素判定。

## 续轮：Linux 低层打包入口按产品选择默认载荷

旧 `d69a796171045a8a76e6034a079f11ca25b56756`，用两份不同 SHA 的合成 ELF 走实际脚本且只解包：`APP_PRODUCT=slint` 不传二进制参数时，Debian 元数据是 Lumen / `infiltrator-slint %U`，包内却是 Shell/NSH 的 ELF；显式指定 Slint 文件及 NSH 默认选项都正常。AppImage 的实际入口也把 Slint 默认为 NSH 文件。旧回放日志 SHA-256 `ffcdc348ad3eb8561df7054a09e30fcafdede963d60dbaa247a4e58e30884a41`；同一个测试在旧入口两个 Slint 子例红、两个 NSH 子例绿。

`73540c032561cbfa4a6dfd1608511cb447d994bc` 仅更改 Deb 和 AppImage 两个低层入口：先从已有产品注册表取得 `APP_BIN`，再从 `target/release/${APP_BIN}` 派生缺省文件；已有显式路径、架构、ABI 前置门和打包工具不变。不改旧成品、不发包、不改 workflow。

固定 `bc95bda0472216bb5b9bf76b75645daf457b00bb`（树 `fd85e17f7507cd5c7c6dd07fcae30e7e34de062f`，与程序同树）在阻断 socket 的 Linux x86-64 环境实际构建并解包三次：NSH 默认只含 NSH 字节，Slint 默认与显式含空格的路径均只含 Slint 字节。元数据和 ELF 检查每包 19/19。缓存中的锁定 Linux 内核资产仅核摘要并复制，不执行。AppImage 两个真实入口分别预检自己的 ELF，并在创建 staging 前有意停止，**没有生成 AppImage**。打包用例 19/19、Linux 质量用例 12/12、模板 15/15、Shell 语法都通过。套件日志 SHA-256 `75b4fc135272658091cbef6576292f1b3bd4a870bbfb9d76a8623b54878a6a1d`，真实封包回放日志 SHA-256 `165fdb4b24cd39b08db1734f3928db22f1231c18b85bae1e748514017d91faff`。

复跑新的四子例（双产品 × 双入口）以及打包套件：

    python3 -B -m unittest discover -s scripts/packaging_tests -p test_linux_candidate_preflight.py -k default_to_the_selected_product_binary -v
    python3 -B -m unittest discover -s scripts/packaging_tests -v
    python3 -B -m unittest discover -s scripts/quality/tests -p test_linux_packaging.py -v
    python3 -B scripts/quality/verify-packaging.py

这些是候选选择和结构证据，不是正式产品的 GLIBC 兼容包、已签名发布、系统安装或真实运行验收。

## 续轮：macOS 入口不再查找已退役的 Ice.app

固定旧 `9f3c7cdbad54576f910518c013715c63cbb5a888`，在 Linux 的合成目录中同时放入 Shell.app 和 Lumen.app。真实 `create-dmg.sh` 无参仍因缺 `dist/Ice.app` 失败，两个显式路径是正常对照。相同回归在旧入口的四个子例失败（三个默认选择和未知产品），显式参数对照通过；旧日志 SHA-256 `913e649db094b40db0d3a790816d734661b1f74a219ff509e23ef6472cffc577`。

`9ac01e78f26d3ff4d05f424892993bb6b73bf3fd` 让 `APP_PRODUCT` 使用原产品注册表派生默认应用目录、DMG 输出与卷名，未指定仍选 NSH。NSH 是 `Shell.app / Infiltrator-NSH-macOS.dmg / Shell`，Slint 是 `Lumen.app / Infiltrator-Slint-macOS.dmg / Lumen`。显式路径（含空格）和 `VOL_NAME` 仍覆盖；未知产品在 staging 之前失败。

实测固定 `59166f0f4f937ad4453f15a472df00a3a43a683c`（树 `ca30919fb9f6723cab92ccb4bd7423d9ea6ed516`，与程序同树）：禁止创建 socket 的实际 Bash 入口在两个产品各自选中正确值后，故意停在临时 staging 之前。用显式选好产品的输入模板运行已有 Info.plist renderer，两套 executable、bundle ID、URL scheme、图标和版本与注册表一致；并未新增通用 renderer 的参数或改变其原语义。包装测试 **22/22**，模板 **15/15**，Apple deferral 与 shell 语法通过。套件日志 SHA-256 `a950af9418b0df166069383f6ae084170af32ae13ecc21a913b217e3df549212`，源码绑定的合成元数据日志 `2a611c2cee084cdd24922b2f742d721450ed5a74979ad585cd51b0d63b28b38b`。没有调用 Apple 目标工具、生成或签名 DMG、安装、运行或发布。

    python3 -B -m unittest discover -s scripts/packaging_tests -p test_macos_dmg_defaults.py -v
    python3 -B -m unittest discover -s scripts/packaging_tests -v
    python3 -B scripts/quality/verify-packaging.py
    python3 -B scripts/quality/apple-ci-deferral-guard.py

### 仍未修改：发行清单的旧字段门槛

同一 `9f3c7cdbad54576f910518c013715c63cbb5a888` 的离线回放用两产品共 20 个合成文件，通过现有生成器核对产品、名字、目标、摘要与 URL；均符合新 `packages` 目录契约。生成器有意保持旧 `latest.artifacts` 为空，避免旧客户端串选产品；现有发布工作流内嵌校验代码却要求该表非空。仅在隔离环境提取执行它的 Python 部分，实际退出 1，见日志 SHA-256 `02da37bfcf05140c759fe3a3c63403fd3cda9d11edf23be655b6d210eeb5c277`。这是未来发行流程需要处理的真实冲突，不是工作流运行结果。没有为绕过校验填回旧表，也没有改发布脚本、触发、Apple job 或工作流。

### 独立合成发行目录校验器（不接入旧工作流）

新增 `scripts/verify-release-catalog-fixture.py`，只读指定的本地合成目录。独立的 `expected.json` 定义版本、文件及其产品/目标/格式；从 `dist/` 的合成标记字节核算长度与 SHA-256，并派生预期 URL 字符串。全量清单与 `latest.packages` 分别按唯一文件名与预期一一对应，且 `latest.artifacts` 必须恰为空对象。同一目标出现 NSH、Slint 或多种包格式有效；两个目录同读错的产品、同计数的重复文件顶替缺项，以及任一摘要或长度不符均拒绝。它不处理真实安装包、不读取签名材料、不访问 URL，也没有被工作流调用。

在固定 `145d9e8e5d14a5c773c9ea174957676dcb70c7df`（树 `d300e8b251227cbc3be313a3846dcf09324a50ec`，与提交的程序树相同）复跑：两产品 18 份相同合成输出，旧工作流仅提取的 Python 检查仍退出 1；新入口连续两次退出 0，旧表填值、对调产品、同计数重复、两清单一致错摘要、两清单一致错长度的负控分别退出 1。socket 和 socketpair 均实测被内核拒绝；本地套件 **11/11**（包含在全部打包 **33/33** 中）、模板 **15/15**。本次完整复验输出 SHA-256 `95926417c5aef439c272344998ccde817c63f4bbbec39c25cc3c104702680624`。生成器、原质量门及全部 `.github` 字节未变；这一结果没有解除旧发行门的冲突。

在无外联的私有验证环境复跑：

```sh
fixture="$(mktemp -d)"
python3 -B -c 'import runpy, sys; from pathlib import Path; runpy.run_path("scripts/packaging_tests/test_release_catalog_fixture.py").get("generate_fixture")(Path(sys.argv[1]))' "$fixture"
python3 -B scripts/verify-release-catalog-fixture.py --fixture-root "$fixture"
python3 -B -m unittest discover -s scripts/packaging_tests -v
python3 -B scripts/quality/verify-packaging.py
```

### Concord 真回环复跑的当前宿主条件

当前不把历史通过标签重新贴到新源码。已有检出和私有合成缓存中未找到锁定的 GNU x86_64 Concord 可执行文件；缓存中的 Rust 库和 Mihomo 不能代替。仅有回环接口且无 IPv4 路由的本地预检，在 `59166f0f4f937ad4453f15a472df00a3a43a683c` 的同一 runner 上还确认浅历史缺少祖先 `ad88600236effc16eef35dad50a502cc9b194a9e`，因此以 2 退出，未运行内核或 Cargo。将来从可证明祖先链的干净检出提供已预置的官方 v0.1.0+3 独立资产（GNU x86_64 预期 SHA-256 `37e26a3c11c7ab8f7a0696561b5fca315f954bd4b8595209df9173caf75c740b`），才可用本文上方 `--suite native` 入口运行 driver/owner/CLI 真回环。不需要真实节点、账户、系统代理或 VPN，也不阻挡其它离线路径。

## 续轮：Android 两规格的构建入口使用同一锁定 NDK

旧 `726f72f4f9ade06bf0b83b96ffbaff2f08e1a720` 的真实 Bash 入口在同一 SDK 并装合成 `30.0.16248370` 与 `30.0.16248371` 时，NSH、Slint 的 arm64-v8a 和 x86_64 均把更高版本传给构建程序；高版本目录未装完整时，两规格反而在开始构建前失败。缺锁定版本时，旧入口仍用旁装版本；显式选错也照样继续。配对回放日志摘要 `ff8769170070ddb02233cc58433b6173a5043d72b8df7e4901c8100ce1ac59d3`。这是对真实入口的合成工具目录回放，不是比较真实 NDK 或出包。

入口现在复用 `android/toolchain.properties` 中与 Gradle 相同的 pin。SDK 默认只找 `ndk/<pin>`；显式覆盖保留原优先级、路径可用自定义目录名，但其 `source.properties` 必须能读出完全匹配的 `Pkg.Revision`。错误或缺失的明确选择在 Rustup/Cargo 之前失败，不默默使用其它版本。测试还验证带空格及 CRLF 的属性、两个规格和两个 ABI，以及原有 flavor/ABI 构建参数；没有改动 Gradle、pin、工作流或发布方式。

固定 `61f55f756fab8602d56e4cde6a83270d10612197`（树 `79fbe9958b4928fc8b8c6dfa97c7653f78a8b84d`，与发布的程序树相同）复跑：NDK 定向 **6/6**（包括双规格双 ABI 子例）、全部打包 **39/39**、APK 校验边界 **8/8**、Android toolchain 自检和 Bash 语法均通过。完整日志 SHA-256 `49016784e6a7594386e84f9d5311fde0fa62afc85b0b09c3262ee9f4e5572ef8`。环境只有回环接口，socket、socketpair 由内核拒绝；Rustup、Cargo、LLVM 符号工具均是使用私有标记文件的测试桩。没有调用真实编译器或 Gradle，没有生成、签名、安装 APK，也没有真机、VPN 或 Actions 结果。

```sh
python3 -B -m unittest discover -s scripts/packaging_tests -p test_android_ndk_selection.py -v
python3 -B -m unittest discover -s scripts/packaging_tests -v
python3 -B -m unittest discover -s scripts/quality/tests -p test_verify_android_apks.py -v
python3 -B scripts/android-toolchain.py self-test
bash -n scripts/android-slint-build.sh
```

## 续轮：Linux 本地构建清单记录可以重跑的正确产品

旧 `2982e7e4d3ddcbaf4956643cec5753d26b6ca864` 的外层 `packaging/linux/build-linux.sh` 首次构建会给低层脚本传入正确产品，但自己写的两条 `artifacts[].command` 丢了产品，且直接拼接未引用的路径。从实际生成清单取原命令，在清空环境走真实低层入口：无空格的两个 NSH 对照正确，两个 Slint 命令却都选择 NSH；有空格时两产品的四条命令都在 ELF 门前切断了参数。给旧无空格命令补上正确产品，低层入口立即恢复正确。这不是低层默认二进制的新问题，也不涉及发行目录工作流。去除私有路径后的对照日志 SHA-256 `0c60d6edda9938d1fe61451adbffb7585b056ca96f76c1988253d3a6d9e9ff36`。

现在生成的命令明确带实际 `APP_PRODUCT`、Debian 的架构实参和 AppImage 的 `APPIMAGE_ARCH`，用按 argv 引用的原始二进制和输出路径。命令仍是清单中的一个字符串，可以从仓库根目录重跑；低层封包、ABI 门、发行生成器及所有工作流不改。

固定 `3326b666fd052000aa78bf8aa22fbed6222c0bc5`（树 `a6ecc98b4477e9f7c094d037a717ada28e99b212`，与发布的程序树相同）复跑：NSH/Slint × Deb/AppImage × 有无空格，清空环境后二进制、输出和产品均正确，实际到达 ELF 检查且在 staging 前刻意停止，**8/8**。ARM64 只验证清单记录 Debian `arm64`、AppImage `aarch64`，未实际运行该目标的工具。定向 **2/2**（含 8 条重放），全部打包 **41/41**，Linux 质量 **12/12**，模板 **15/15**，Bash 语法通过。完整复验日志 SHA-256 `12d2539b9285c011a2740a6336d2ae2e820356635c5be47cdbde259f839eaa94`；内核拒绝 socket 和 socketpair。未生成、安装、签名或运行真实产品包，不是 GLIBC 发行兼容证据或 Actions 结果。

```sh
python3 -B -m unittest discover -s scripts/packaging_tests -p test_linux_build_replay.py -v
python3 -B -m unittest discover -s scripts/packaging_tests -v
python3 -B -m unittest discover -s scripts/quality/tests -p test_linux_packaging.py -v
python3 -B scripts/quality/verify-packaging.py
```

## 续轮：CLI 诊断检查当前选中的 Concord 资产

在旧 `61bb00f443af8563c9a467210681491496ff3d43`（树 `61a6f184616f6d5c3e60717fe0f2ee8914a2f07e`）的合成临时目录，同一个真实 CLI 先通过 Mihomo 对照，再经 `profile current` 确认活动引用是 `concord/office`。锁定 Concord 文件并不存在；旧 `doctor run --only version.binary_available --json` 却继续从合成 Mihomo 路径给出 Pass 和退出 0。活动引用前后字节不变。在只允许测试与 CLI ELF 的隔离回放中实际 **0/1**，nextest `8ef12e5a-54c6-4289-974d-d6985c5ae21b`。

当 CLI `doctor run` 的原过滤条件包含这条检查，且已观察到当前选择的是 Concord 时，现用已有 Concord 资产验证器检查目标平台、本地常规文件和锁定 SHA-256，Unix 另查执行权限位。缺失、错摘要或检查失败以原检查 ID、分类和 JSON 结构返回 Fail，CLI 退出 1。它不会启动 `--version`、`-t`、控制器或内核；通过也只表示当地资产通过检查，不代表进程就绪。Mihomo 对照、未选择 Concord 和其他检查保留原行为，未写活动引用。

固定 `274caf5e3c42d3f7b10fc3c8619a6ad894716a68`（树 `f525f35ff11fbc6e184f286c86ad4cb423adc617`，与发布程序同树）：实际隔离 CLI 的 Mihomo/Concord 切换见证 **1/1**，nextest `7fef7c51-c617-4c5c-ad6c-a27dcdf50de5`；独立合成错摘要单测 **1/1**，`5a412801-5c9b-4294-826a-5038444a2304`（84 项未选，不是全量 CLI）。旧、新切换见证只做了 Rust import 资格名整理，断言与回放相同。CLI 回放使用净空临时家目录、仅核准的测试与 CLI ELF、禁止执行临时输入及创建网络套接字；错摘要单测仅检查自己创建的惰性字节。未使用真正 Concord 资产、用户配置、网络或系统代理，也不算移动平台、运行或 CI 通过。

在无外联、隔离的 Linux 验证环境可复跑：

```sh
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features \
  --build-jobs 1 --test doctor_active_engine
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features \
  --build-jobs 1 --bin infiltrator -E 'test(wrong_concord_digest_is_a_failing_diagnostic)'
```
