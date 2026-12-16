# infiltrator-ios

> 层级：L3

iOS host adapter seam：承接 Swift/Objective-C bridge、NetworkExtension、扩展进程和 Keychain 等平台生命周期。

此 crate 与 Android host 分开；不得把 `VpnService` 语义移植为 iOS 实现。

此处没有可打包的 Xcode 应用、签名或 Packet Tunnel Extension。NSH 和 Slint 的 Android 入口不代表 iOS 已可运行；iOS 需要独立的扩展授权、Swift 宿主与设备验收。

在原生 Packet Tunnel owner 接入前，C ABI 启动/停止保留现有失败值 `-1`，运行查询返回 `0`。
传入描述符不代表已建立隧道，接口不读取或接管它。这只可由纯宿主测试验证，不是 iOS 真机证据。

纯宿主回归（无需 Xcode、签名或设备）：

```sh
cargo nextest run --locked -p infiltrator-ios --lib --build-jobs 1
```
