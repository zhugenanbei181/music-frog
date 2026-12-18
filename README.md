# Infiltrator

> 层级：L1

Rust 跨平台代理客户端。`0.80` 分支只保留两种界面：**Shell（NSH）** 和 **Lumen（Slint）**。它们共用配置、订阅、代理选择、DNS/TUN、诊断与 WebDAV 的业务层，由同一个平台会话管理内核。界面不另起进程、解析内核配置或维护第二份运行状态。

## 选择界面

| 产品 | 桌面入口 | Android flavor | 说明 |
| --- | --- | --- | --- |
| [Shell · NSH](crates/infiltrator-nsh/README.md) | `infiltrator-nsh` | `nsh` | 原生控件；Linux 使用 GTK 4 |
| [Lumen · Slint](crates/infiltrator-slint/README.md) | `infiltrator-slint` | `slint` | Slint 声明式布局 |

桌面目标为 Windows、Linux、macOS；两种 Android 安装包分开构建。这里列的是源码入口，不代表发行认证。Apple 自动构建仍暂停，iOS 只有宿主桥接层。各平台和操作的已验证范围见[平台矩阵](docs/PLATFORM_MATRIX.md)与[收口记录](docs/CLOSURE_QUESTIONS.md)。

## 内核

同等级支持 Mihomo、sing-box 和 [Concord 原生 Rust 内核](crates/concord-driver/README.md)。Concord 作为独立桌面进程接入共享 Core 端口；与另外两个内核一样，产品不内置、不自动下载、不替换用户原配置。按 [CLI 说明](crates/infiltrator-cli/README.md) 放好对应架构的官方二进制，关闭已有桌面会话后导入一份 Concord 配置：

```bash
cargo run --locked -p infiltrator-cli -- profile concord office --import ./office.yaml
```

然后启动任一界面。程序检查资产摘要和配置，按当前活动配置选择内核；未验证的操作保持不可用。Concord 的回环代理支持与 Android VPN、系统代理、TUN 是不同的能力。

## 开发构建

```bash
cargo build --locked -p infiltrator-nsh -p infiltrator-slint -p infiltrator-cli
cargo run --locked -p infiltrator-nsh
# 或
cargo run --locked -p infiltrator-slint
```

Linux 需安装 GTK 4（含开发文件）、pkg-config、OpenSSL 及图形栈开发依赖。Mihomo 本地资产另用 `bash scripts/fetch-mihomo.sh` 准备。Android 构建见 [Android 文档](android/docs/README.md)。

[使用说明](crates/infiltrator-contract/docs/README.md) · [验证命令](TESTING.md) · [文档地图](docs/README.md)
