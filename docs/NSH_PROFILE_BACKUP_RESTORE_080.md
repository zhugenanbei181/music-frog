# 0.80 NSH 配置列表：恢复单份订阅备份

> 层级：L2。范围仅限 Profiles 行内的 `RestoreSubscriptionBackup`，不是 Editor 快照恢复或 Sync 备份。

## 操作约束

文件存储还原非活动配置时，校验并写回备份内容，**保留原 `.bak`**；清除备份是另一项操作，见[存储实现](../crates/lurker-profile-store/src/profile_files.rs)和[现有文件存储用例](../crates/lurker-profile-store/src/profile_files_tests.rs)。

打开确认单不会提交；确认单固定到当时的宿主、Core 会话和配置行。列表必须处于 Ready，条目仍非活动、有备份，并与打开时观察到的 ID、名称、来源及可用的工作区身份相符。换代后即便 ID 与显示名都相同，也要重新打开确认单。搜索暂时隐藏再显示该行，不会重置未完成的写入。

确认键在请求发出时锁定。新 UI 读取[后端真实恢复结果](https://github.com/zhugenanbei181/music-frog/commit/e17297bee71e30493588401ac989d43d0debb8b2)：必须是同一次打开、同一配置、同一个非空 CoreScope 的 `Restored`，再由原宿主重新读取 Ready 目录，才显示恢复成功；**备份仍在是正常结果**。读回暂时失败只重读，不重发恢复。无备份 `NoBackup` 单独显示；普通 `Completed`、来源不符及不明确的传输结果都不是恢复成功的凭证。明确的可重试拒绝仍可由用户重新确认。

在旧 [b9f81ec](https://github.com/zhugenanbei181/music-frog/commit/b9f81ecf5fae739a5403feddbcb7a83fe6e8aecd) 中，UI 要等 `has_backup=false` 才收起；那是模拟目录变化，不是文件恢复成功的必要条件。不要手动删除备份来消除旧界面的等待提示。

## 最新验证：保留备份

- **真实临时文件 + 生产命令**：`c73c7501` 程序/测试、公开 `e17297be`。复跑 `cargo nextest run --locked --offline -p infiltrator-composition --test subscription_backup_receipt`。3/3，零跳过（`446eb541-2f7e-48c5-b71a-087a17ca2ebc`）。实际写回原内容且备份保留；另验无备份、活动配置和过期 scope 未产生假成功，不启动内核。
- **NSH 挂载界面**：同一合成宿主曾在收到旧式完成回执、重新发布 Ready 和 `has_backup=true` 后仍卡住，固定 `02b20254` 的针对性回放 0/1。精确组合 `b02f9f972562d1318404fc97f416eecc5d5e6bb6`（tree `724e547e728bd4d14e38473b3ec660b1fb9b533c`）的 NSH 库及完整配置目录套件 **173/173，零跳过**（`7f5c0851-d1b1-4002-9ffe-9352986832d3`）；见下方同一完整套件命令。新的 UI 接受保留备份和正常的文档修订变化，`NoBackup`、错误 profile、缺失/错误 scope 和旧式回执均不会被报为已恢复。实测 ELF SHA-256 `1e05fc6c2200a09e68d29de6dca98219218cf0563a915f3b90588af144495358`。
- 这两组分别验证真实临时存储与合成宿主中的用户操作。未读取用户自己的配置/备份，也不是原生真机或独立 CI 结果。

## 早期合成证据：归属、去重及目录消失场景

- 旧产品源 `292f0651ad9e2050e9f7656d5844d2b1f6eeccab`，仅叠加合成夹具的固定提交 `08115dd6e9561e2a0a6975258653d5aa9774c5b1`：5 项全红，另 15 项未选，Nextest `0acab3fc-3c6a-4dc6-925f-aa1e61d43805`。重按产生 **3 次**实际宿主尝试而非 1 次；旧确认对同一个合成 NshHost 内的替代 Core、Empty 附旧数据和活动配置各产生 **1 次**而非 0 次；另一用例观察到换代后旧确认仍在屏幕上。
- 修复源 `89509b1586663a672430e9d2656b6eb2d0fc2b82`（程序与测试发布前冻结，tree `37185bb03ffbf586d16cb75a7df522fb49624780`）：NSH 库和完整 Profiles 目录测试 **170/170，零跳过**，Nextest `8cd73595-369d-4cc5-a6f6-6c5a03f4c5c0`。其中 7 项行内恢复测试覆盖上述旧行为，以及保留原目标的拒绝重试、取消、同会话来源替换和不确定传输后过滤/重读不重发。
- 核对了实际执行的 Linux x86-64 目录测试 ELF：121,229,936 字节，SHA-256 `d88e372514f5dae512576b74aa21fa8694bec1f8b562178a91197e6e00d87269`，含新 7 项用例和生产反馈标签。首次混用跨检出目录缓存得到旧 ELF（仅 5 项）的运行已作废，未计为修复验证；独立复跑应给本次 checkout 单独的构建目录。

在 Linux 上，以离线依赖、临时 HOME/XDG、无外部网络的测试环境运行：

```sh
CARGO_TARGET_DIR="$(mktemp -d)" cargo nextest run --locked --offline \
  -p infiltrator-nsh --no-default-features --build-jobs 2 --lib --test profiles_catalog
```

只重放七条新增用例时，将最后的 `--lib --test profiles_catalog` 换成 `--test profiles_catalog -E 'test(inline_backup_restore_)'`。这是挂载 NSH 控件、在同一个合成 NshHost 内更换 Core 并记录每次实际派发的无头回放；这七条没有单独模拟更换整个 NshHost 对象：未读取或恢复真实备份，未访问真实订阅、账户、桌面或 VPN；不代表原生像素、设备、跨平台或 CI 验证。
