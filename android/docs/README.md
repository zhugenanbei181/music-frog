# Android 文档

> 层级：L3

- [产品与宿主规则](ANDROID_PRODUCT.md)：进程、持久化、授权、输入、设备证据。
- [工程地图](../README.md)：NSH 与 Slint 的构建入口、Gradle 源集和产物。
- [Rust 宿主](../../crates/infiltrator-android/README.md)：快照、命令、owner 身份与 IPC 边界。

Android UI 只能消费 owner 的权威读回。Activity、渲染层和 IPC 适配层不能用默认值或临时标志补造底层未决状态。
