# infiltrator-desktop

> 层级：L3

桌面 host adapter 与产品会话：core 进程、目录、权限、系统代理、托盘、凭据和退出清理。[NSH](../infiltrator-nsh/README.md) 与 Slint 桌面产品由相同 application/ports 组合；Slint 入口见 [infiltrator-slint](../infiltrator-slint/README.md)。

桌面宿主负责 OS 资源，不重复业务用例。

NSH 和 Slint 共用的桌面诊断与 CLI 从同一活动配置读取内核身份；`version.binary_available` 共用 Concord 的被动资产检查，只读取本地目标、文件、锁定摘要和 Unix 执行位，不启动程序。未接入检查的其他引擎不借用 Mihomo 作答。此项通过不等于内核正在运行。

`DesktopProductSessionBinding` 同时提供当前 backend 的 `CoreApplication`、`ProfileApplication` 与 host handles。Profile application 与 Mihomo/sing-box/Concord backend 使用同一 engine-scoped profile store；跨引擎切换或恢复后，调用方必须重新获取 binding，旧 binding 的 profile 请求仍由 active-reference revision 与 Core owner authorization 围栏。

## Concord 桌面会话

[CLI 安装与选择配置](../infiltrator-cli/README.md) 后，NSH 和 Slint 均通过 `DesktopProductSession::open` 解析同一活动引用。初始打开、同引擎换配置和跨引擎切换使用共用的 revision/owner 围栏；更换 Concord 文档必须重组 owner，不得把 YAML 当作 Mihomo 热更新。若新配置预检失败，现有进程应继续运行。新会话从控制器读回实际版本，只有 Linux x86-64 glibc 目前有出站列表/选择、路由模式读取/设置的真实进程证据；其余五个桌面发行目标仅锁定资产，不继承这些控制能力。延迟测试、连接管理、日志和配置热写均不开放。移动平台的 VPN owner 不通过这个桌面入口启动。

本机可按下列方式验证真实进程，使用临时 home 和内存凭据存储，配置仅包含本地 DIRECT / REJECT 选择器，不需真实订阅或 TUN：

```bash
unset INFILTRATOR_CONFIGS_DIR
CONCORD_TEST_BINARY=/absolute/path/to/concord \
  cargo nextest run --locked -p infiltrator-desktop --test concord_owner --run-ignored only
```
