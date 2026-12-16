# infiltrator-android

> 层级：L3

Android Rust host adapter：UniFFI/JNI、产品组合、VPN application 接线、路由计划和与 Kotlin 宿主的 typed 边界。`:vpn` 进程是 Android Core owner；NSH 和 Slint UI 通过宿主接口消费同一事实。

`AndroidOwnerOperation::CoreVersionManagement` 将 engine-scoped 版本查询、安装、激活、卸载、回滚及安装任务观察/取消送入 `:vpn` 唯一的 `CoreVersionManagementApplication`，并通过 typed enum/record 返回结果。Rust nextest 覆盖该请求、读回和 revision 语义；Kotlin 绑定、APK 与 Android 设备行为仍须单独验收。

Android 的两个 UI feature 互斥：`nsh-ui` 在原生 `NshView` 中挂载 Shell 的 `App`，
`slint-ui` 通过 `NativeActivity` 初始化 Lumen。两者从同一 owner IPC 读取快照；
`owner_snapshot` 只接受匹配产品且 `capabilities.host == Android` 的结果。基于渲染时显示的
CoreScope 提交命令，缺少身份时返回 NotReady，不从更新的快照推测身份。

`owner_command` 模块是 UI 进程与 `:vpn` owner 之间的 typed 产品命令通道：owner 的终态携带它真正产出的 typed `CommandOutput`（脚本导出审阅、快照还原审阅、订阅过滤器生效等），Android host 将其交给 NSH 或 Slint 表面，共享 reducer 因此把「已派发」的业务结算为带 owner 身份的「已观测」。owner 没有给出 typed 输出的命令仍然是纯确认，共享 reducer 保持「已派发」而不伪造 owner 身份；owner 给出的拒绝仍是 owner 自己的 typed `Failure`。

本 crate 不实现页面。授权、前台通知、TUN FD 和撤销由 Android 系统宿主管理。
测试入口：`cargo nextest run --locked -p infiltrator-android --lib owner_snapshot`；
构建和设备验收见 [Android 工程地图](../../android/README.md)。仅运行宿主侧测试不能替代两个移动端产物验收。
