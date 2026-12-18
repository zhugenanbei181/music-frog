# CLI: the selected engine, not an unrelated Mihomo file, supplies binary evidence

> 层级：L3

The actual `doctor run --only version.binary_available --json` was exercised against temporary homes with invalid JSON, an unsupported active-reference schema, a valid unrecognized engine, an active sing-box, no selection, and the existing Mihomo/Concord controls. All five new cases used only non-executable (0644) inert data; the temporary filesystem was noexec, network sockets were denied, and no kernel or service was run. With read-only probes registered only for Mihomo and Concord, a selected sing-box or other unmatched engine produces `skip`, not an installation failure or a Mihomo repair hint. A broken selection is a structured `fail` without raw document text. When no profile is selected the CLI retains the default Mihomo probe. Under the existing report exit convention, skip-only returns 0; read the check status, not just the exit code.

| Same three integration-test executables | Observed |
| --- | --- |
| Test-only source `6c60d6de2c5d3ac04a098777e1d70405731621ef`, unchanged prior product binary `4b692a082e089d26ddbc031f059c7ba448462544ccc7b56640040f4772dce1c2` | 15/19, zero skipped, run `37042e82-31f0-4a46-abfd-137c709ae62d`. Four new checks failed: three cases incorrectly pointed at the non-executable Mihomo file, and the old explanation did not describe the selected-engine scope. |
| Fixed source `92db48e08bb712fff189e515acb4e39bbe3f993a`, CLI `52e4d228c20f0c4c11eb775aade9bdc7b55e5ad9ea76af45d9688c2e21880e48` | 19/19, zero skipped, run `699f445b-1d4e-481e-9b79-7cb0c376d657`. Separately, the file-backed stale profile reader passed 1/1 (`ed7d627d-8325-4f5f-a2d7-bb1b5751306b`, 85 unrelated unit cases unselected). |

```sh
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --test doctor_active_engine --test doctor_read_only --test profile_read_engine
cargo nextest run --locked --offline -p infiltrator-cli --no-default-features --build-jobs 1 \
  --bin infiltrator -E 'test(=context::profile_read::tests::a_catalog_read_rejects_a_changed_owner_or_new_revision_of_the_same_choice)'
```

This is a Linux CLI scope/diagnostic result, not a GUI, live-core, network, mobile, or CI receipt.

### 桌面与 CLI 的内核资产诊断读取同一活动选择

NSH 和 Slint 使用同一桌面 `storage::doctor()`。此次直接调用该生产入口的 `version.binary_available`，并在同一临时家目录、同一活动引用上，运行真实 CLI 的 `doctor run --only version.binary_available --json`。比较检查的 ID、分类、状态、摘要、明细和建议，不要求两次调用的时戳相同。桌面现在绑定 CLI 已用的同一个 Concord 本地资产检查：目标及 SHA-256 仍由既有组合/driver 实现，没有复制规则或启动程序。

| 活动状态与惰性文件 | 原桌面与 CLI | 修复后共同结论 |
| --- | --- | --- |
| 无记录 / 明确未选 / 选中 Mihomo | 三格已一致 | 检查 Mihomo；合成文件权限 0644，正确报告不可执行 |
| 选中 Concord，无锁定文件 / 有错误摘要的文件 | 两格均错查 Mihomo | 分别报告 Concord 资产缺失 / SHA-256 不匹配 |
| 选中 sing-box / 合法但没有探针的引擎 | 两格均错查 Mihomo | 明确 `skip`，不建议修复 Mihomo，也不推断已安装或缺失 |
| 活动引用损坏 | 错查 Mihomo | `fail`，无法确定要检查的引擎，不回显坏内容 |

测试源码在红绿两边完全相同（Git blob `d3ba31732caf82096226d96fa4b0708307df8116`）。测试专用基线 `a0a9a426da10f0fee874b2c7e947a8a8741f0a49`：桌面聚合测试 **0/1**，八种状态中三种一致、五种不一致，run `15e70c6f-a88a-43a0-997a-fd5112a671d7`；成对 CLI 可执行文件 SHA-256 `52e4d228c20f0c4c11eb775aade9bdc7b55e5ad9ea76af45d9688c2e21880e48`，其独立 CLI 回归 6/6。固定源码 `04f01e493988605fb24ed0bcc310330870fa73b9`：**八种全部一致**，桌面聚合测试 **1/1**、0 跳过，run `5e75442e-0379-460b-8236-3cd231e04294`；独立 CLI 回归 **6/6**、0 跳过，run `eff790c9-af87-49e8-9bb8-7712a4ef52f6`，CLI SHA-256 `fd593130fe5ec69a7a387d1a973bc03ff682ef32f97b3bec47adf60f5bbee935`。

Linux x86-64 glibc、有锁定依赖的环境可复跑。显式设置成对二进制才能重做上述跨入口比较；不设置时该测试仍验证桌面预期，但不会调用 CLI：

```sh
cargo build --offline --locked -p infiltrator-cli --no-default-features --jobs 1 --bin infiltrator
MUSICFROG_TEST_CLI="$(realpath "${CARGO_TARGET_DIR:-target}/debug/infiltrator")" \
  cargo nextest run --offline --locked -p infiltrator-desktop --build-jobs 1 --test selected_engine_doctor
cargo nextest run --offline --locked -p infiltrator-cli --no-default-features --build-jobs 1 --test doctor_active_engine
```

实测时使用独立临时目录、内存凭据、不可执行的 0644 合成资产与断网沙箱。每个场景由夹具设置；逐次回读确认诊断调用本身不改写活动引用或测试资产。此处验证共享桌面后端，不代表实际 NSH/Slint 窗口、完整诊断、成功启动内核、VPN、移动设备或线上 CI。

公开修复：[79ca725f](https://github.com/zhugenanbei181/music-frog/commit/79ca725f287cdfcb401af78d3610b70472131e4a)。要在独立检出重建旧红，只将此提交的 `crates/infiltrator-desktop/tests/selected_engine_doctor.rs` 复制到它的父提交编译，分别为两边指定该版本构建的 CLI。原 CLI 的专用摘要错误测试亦单独 1/1（另 85 未选），run `3d7e15f8-81d9-4acd-adcf-ee555357fef6`。
