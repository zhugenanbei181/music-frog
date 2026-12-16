# 两种界面的选型与接入

> 层级：L2

0.80 保留 Shell（NSH）和 Lumen（Slint），不派生第三套产品。平台与界面是两个维度；同一界面的桌面与移动版本共享 UI 组件，宿主分别接入桌面会话或 Android 的远端 owner。

| 需求 | 建议从哪里开始 | 不应在哪里实现 |
| --- | --- | --- |
| 原生控件、平台导航、紧凑布局 | [NSH 页面](../crates/infiltrator-nsh/README.md) | 不在控件里访问网络、写配置或持有内核 |
| 声明式布局、组件动效 | [Slint 表面](../crates/infiltrator-slint/docs/SURFACE.md) | 不把 Slint 属性当成成功回执 |
| 两套界面共同需要的能力 | [共享契约](../crates/infiltrator-contract/docs/README.md)和[呈现层](../crates/infiltrator-presentation/README.md) | 不为同一能力分别维护两份业务状态 |
| 新内核或平台 | [引擎与端口](CORE_BACKENDS.md) | 不从 UI 调用驱动或凭名称推断支持范围 |

## 从一次操作验证接线

以切换代理组为例：从当前快照取得组标识和 revision，提交类型化意图，等待 owner 在对应实例读回选择。若发生切换、权限失效或 revision 过期，刷新快照并提示用户，不把按钮点击当成成功。桌面绑定在每次操作时读取，移动端只经 IPC 跟踪 `:vpn` 会话。

新增页面需在两端分别验证正常、失败、重试和不可用状态，并检查标准、紧凑两种视口。无头回归、真实窗口截图、目标机安装和端到端交互分别记录；任何一项都不能替代另外三项。各平台状态见[交付矩阵](PLATFORM_MATRIX.md)。
