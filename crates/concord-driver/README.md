# concord-driver

> 层级：L3

本包把 [Concord](https://github.com/concord-net/concord) 的独立 Rust 桌面进程接入共享 Core 端口。它不依赖产品或 UI 包，不启动系统代理、TUN 或 VPN，也不下载、链接或分发 Concord。上游独立程序采用 GPL-3.0-or-later，须单独获取。

## 资产和配置

- 使用 [v0.1.0+3 独立可执行文件及 SHA256SUMS](https://github.com/concord-net/concord/releases/tag/v0.1.0%2B3)，不是压缩包、动态库或其他内核。控制器版本为 `v0.1.0`，不含重构建后缀。文件名和摘要由 `official_asset` 按 Rust 编译目标返回，覆盖 Linux GNU、macOS 和 Windows MSVC 各自的 x86_64、aarch64。列入资产表不等于在该目标上通过验收。Android 的库接口不走桌面进程路径。
- 宿主显式提供可执行文件和工作目录的绝对路径、已选配置的完整字节及实例标识。禁止从 PATH 搜索内核。驱动在原生预检和启动时分别核对 SHA-256。二进制所在目录和运行目录须由当前用户独占写入；路径校验不代替主机文件权限。
- 文档身份为 `concord` / `concord-yaml` / 1。纯 codec 只检查 YAML 语法和根映射；`validate_profile` 用 [`concord -t -c`](https://github.com/concord-net/concord/blob/v0.1.0%2B3/docs/usage.md) 验证运行副本，不启动服务。原生检查失败、报告不可解析或产生改变行为的警告，均拒绝激活。错误不回显配置、令牌或原生警告原文。
- 每次启动生成私有运行目录和独立的回环控制器地址、随机令牌。覆盖运行副本中的管理端点和 LAN 开关，删除外部面板入口；不改写用户的原文。使用 `concord run -c <副本> -d <私有目录>`，不共享另一引擎的缓存或工作文件。依赖持久本地 provider 文件的配置需单独验证。已激活文档不支持原地替换；上层切换配置需重建 owner。
- 本驱动只接入本机客户端用途。请使用仅回环的 `mixed-port`、`port` 或 `socks-port`，端口由配置声明。拒绝开启 TUN、透明转发、命名服务监听和非回环 DNS 等配置；不把进程存活或控制器就绪解释成代理流量已生效。

## 接线与证据

同一个 `Arc<ConcordProcess>` 同时提供 `CoreProcess` 与 `CoreReadiness`。把它的 `operations()` 交给后端 bundle，构造 Core actor 后调用 `bind_owner_core_scope`。驱动核对 owner、实例、代次、会话与实时版本。代理组选择在写入前重新读取清单并比对 revision，切换后必须读回目标成员；路由策略也必须读回一致。详情、延迟测试及手动偏好等未验证能力不冒充可用。端口是否开放由宿主按平台和证据决定。

```bash
cargo nextest run --locked -p concord-driver --lib
CONCORD_REAL_BINARY=/absolute/path/to/concord \
  cargo nextest run --locked -p concord-driver --test native_loopback --run-ignored only
```

第二条测试通过真实公开端口覆盖资产与配置检查、托管启动、控制器鉴权及版本、回环 SOCKS5 传输、清单和选择读回、三种路由策略、旧 revision、旧 generation 及同一激活中的错误版本拒绝。停止后核对 PID 和临时目录清理，并从驱动外部确认管理接口与 SOCKS5 监听都已关闭。仅使用本机回环夹具，不访问公网节点，不替代产品 UI、移动设备、TUN 或外部线路的验收。
