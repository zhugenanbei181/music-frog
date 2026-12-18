# NSH 配置目录 → YAML 编辑器：键盘回归（0.80）

> 层级：L3

证据来自 Linux 桌面语义的软件挂载：真实 NSH 路由、控件树、焦点与键盘，连接只读合成 owner。没有连接真实账户、配置文件、代理或 VPN；不是 GTK 原生画面、Android/iOS、发布包或全平台验收。不同批次的用例有重叠，不能将 13 和 17 相加。

| 问题与公开修复 | 修复前的直接观察 | 修复后的直接观察 |
|---|---|---|
| [返回键的 Edit 焦点归属](https://github.com/zhugenanbei181/music-frog/commit/9d647889cc1d68b084a1a687216eabbeec7a3305) | 同一个宿主把同 ID 的配置切到另一代 Core；返回目录后没有重新选行，Enter 又替新 Core 发了一次读。原 Core 未变、原行消失两个对照都通过。3 例中 2 过、1 败。 | 原 owner 的 Back → Enter 仍能打开同一文档；原行失效时焦点退回工作区；替代行需用户明确选择才能打开。编辑器完整套件 **13/13，0 跳过**。 |
| [延迟打开时重按 Enter](https://github.com/zhugenanbei181/music-frog/commit/f904bf7b1e7c56139637bcea304f521bfaba27d9) | 首次打开/返回后，用 Enter 再开并挂起此读取。立刻再按 Enter，账本已有 **3** 个读取（包括准备步骤），且 YAML 已提前显示；预期为 **2** 个且继续停在目录。另一个离开目录到设置页的对照通过。2 例中 1 过、1 败。 | 第一次读取未结算时不会重复派发或提前导航。读错误后保留焦点，用户可直接 Enter 重试；旧 owner 有挂起读取，不阻塞新 owner 同 ID 行的显式打开；迟到/取消不抢走设置页。编辑器完整套件 **17/17，0 跳过**。 |

## 从公开源码复跑

每次在对应公开提交的**独立干净检出**运行。依赖已缓存时可加 `--offline`；这里的指纹来自离线、单编译/测试作业、无外网的运行。完整通过指：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --test editor_draft_navigation --test-threads 1 \
  --no-fail-fast --no-tests fail
```

要看旧行为，只在一次性检出内、保留该提交的测试文件，将 `crates/infiltrator-nsh/src/pages/profile_row.rs` 换为该公开提交的父版本，再运行相同命令并追加相应过滤器（需要本地已有父提交）：

- 焦点归属：`-E 'test(profile_focus::profiles_editor_back_)'`。
- 延迟操作：`-E 'test(=pending_open::repeated_enter_does_not_resubmit_a_pending_profile_document_read) | test(=pending_open::finishing_or_canceling_a_pending_read_does_not_reopen_an_abandoned_editor)'`。公开通过版本另含读错误重试和新 owner 可用性两条正对照。

## 实际运行指纹

受测生产文件 `profile_row.rs` 的 Git blob：焦点红 `752bf7489896ef8a088e45bb50a5bf3944539467` → 焦点绿/延时红 `4202b59988f91fdcf1784468d90e11bfc46ae17e` → 延时绿 `80193da7c22ac9eb7052ffa745889eeb71c29920`。两个绿色提交的生产与测试文件逐字节核对；延时红的原始两条断言在绿色测试文件中原样保留，之后才追加两条正对照。未声称累积了其他工作后的整个公开分支已按同一方式构建，也不要求不同机器重建出相同二进制。各阶段重新发现并执行新的测试 ELF，共享缓存的旧 ELF 在执行前后未变。

| 阶段 | Nextest run ID | 测试 ELF SHA-256 | 原始文本运行日志 SHA-256 |
|---|---|---|---|
| 焦点红 | `57d0c339-1df4-4e00-a2a4-fbae1de6d8dc` | `5e6bf863cf7ae8900d38f7cba999672ad3587dab38b905e6602bac62d3607dc1` | `415afb98cc6afb44e9377d7134437ba0ab1a30934a7f6293eedb7cd88930d370` |
| 焦点绿 | `26d4667d-5b02-4fe5-92a3-3e4daf69a7e9` | `bc5692b8ed64bc2f39b0547247c54039662bb7ce4e4fff260c874ec392636fa5` | `c5b8f6a61b2d1f676fd8a6812aa7319a9fb638c757e50428a8260f924afc370a` |
| 延时红 | `b9442cc5-5f00-4635-ac03-755edd18e4c6` | `f687e235de9035d6164513a5bca363afad6f297faef46cc0cac00d2f3ff265d9` | `93b49e7c844ba20efdfe07d3f50daebb5c725bd5a1299da7694e0ff9209a3055` |
| 延时绿 | `030130f5-48f2-4c1c-b9c5-97b115e13162` | `d1de03d43f77892a68ba540712dddaf19d1674a359f4d7a87942e6ebc14548c7` | `a7fd648052c0c447f7043fd038f16ad42e77af050e99664b7a6ece24c15423bc` |
