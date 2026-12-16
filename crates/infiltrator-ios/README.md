# infiltrator-ios

> 层级：L3

iOS host adapter seam：承接 Swift/Objective-C bridge、NetworkExtension、扩展进程和 Keychain 等平台生命周期。

此 crate 与 Android host 分开；不得把 `VpnService` 语义移植为 iOS 实现。

此处没有可打包的 Xcode 应用、签名或 Packet Tunnel Extension。NSH 和 Slint 的 Android 入口不代表 iOS 已可运行；iOS 需要独立的扩展授权、Swift 宿主与设备验收。
