# 0.80 NSH 界面推进

> 层级：L2

只登记已落地的行为和复跑方式。无头回归使用隔离的合成 owner，不等同于真机、发版或完整跨平台视觉认证。

相关复跑记录：[配置行内恢复](NSH_PROFILE_BACKUP_RESTORE_080.md)、[编辑器键盘归属和重复 Enter](../crates/infiltrator-nsh/docs/NSH_EDITOR_KEYBOARD_080.md)、[命令回执与断链](../crates/infiltrator-nsh/docs/NSH_OWNER_COMMAND_RECEIPTS_080.md)、[桌面与 CLI 的按内核诊断](../crates/infiltrator-cli/docs/CLI_SELECTED_ENGINE_DOCTOR_080.md)。

## 代理选择：旧页面不会操作新内核

源码 [`38535686a02b91251c18c0f28105291929f99246`](https://github.com/zhugenanbei181/music-frog/commit/38535686a02b91251c18c0f28105291929f99246)。渲染行携带 Core 激活身份和库存修订号。内核换代即使复用代理 ID、组名和修订号，旧行也不会把选择或测速交给新会话；停机行只读，收藏、详情和探测不会混用旧来源的数据。

在 NSH 真实无头 App 中筛选代理、点击、等待 owner 显示已选，换成复用 ID 的会话，再核对停机不可按和新会话读回。整套 NSH **178/178** 通过（0 跳过）；之前固定基线为 175/175。格式、行数、导入、CI 触发器和测试政策也通过。

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast --no-tests fail
```

Nextest 运行 ID：`e71b7460-b8ca-4b6a-9c95-da491fd9793e`。本轮未向公网节点发请求。

本地日志 SHA-256：`ee2b700dbaecca93f017439bf91c18f93e234bed6f031877b02aade2309efbd2`。

## 首页、配置与工作区

源码 [`6e49ce955bcec34c70b3e006671f6ac9de35e80d`](https://github.com/zhugenanbei181/music-frog/commit/6e49ce955bcec34c70b3e006671f6ac9de35e80d)。按实际操作收口：

- 首页启停单飞，等实际 owner 状态才解锁；失败在原控件旁提供重试。出口、运行时长、流量和波形只显示观测值，换代不复用旧数据。
- 配置支持按名称或类型搜索。清除搜索返回输入焦点、保留当前配置。加载、无配置、失败和无匹配分开呈现；换配置等真实读回，失败可选择原目标重试。
- 桌面支持显式返回和键盘返回，窄窗口可直接进入观测。设置按钮以稳定身份恢复输入目标，失败与空态有独立回读。真实 Tab 定位后连续两次 Enter 会提交相反值，并收到两次 owner 读回。

沿本页同一命令复跑整套 NSH：**195/195** 通过（0 跳过），含首页、配置、工作区和旧回执隔离；格式、行数、导入、本地化与 CI 触发器门通过。Nextest ID：`616dcfbc-e48a-4b38-bf19-3c957579e586`。

本地日志 SHA-256：`20a07a2e5e536d2a53457e23a33c72357da060c18f6dd427c32c38d2c9db59c9`。

## 代理组：按确认的次序向上或向下移动

源码 [`070dfbe921d682de836f27060b8b980e750a93ac`](https://github.com/zhugenanbei181/music-frog/commit/070dfbe921d682de836f27060b8b980e750a93ac)。显示次序、上下箭头可用性和提交次序使用同一套共享排序。移动可见组时仍写入完整组序，隐藏组保留原位置；等 owner 回读后才重排，连续移动不会重复发送上一次的位置。

真实 NSH 无头 App 连续点击两次并延迟 owner 响应：未响应前画面不提前重排；两次确认后逐步移动，最后顶部不能再上移，隐藏组仍在提交中。全量同一命令 **197/197** 通过（0 跳过），格式、行数、导入和 CI 触发器检查通过。Nextest ID：`d9a9b53f-41c4-42e9-9642-f631d44b5767`。

## 导入表单：输入提示不再混在暗底里

源码 [`da5bc6e90bd271f006cbbc41566d617da623728e`](https://github.com/zhugenanbei181/music-frog/commit/da5bc6e90bd271f006cbbc41566d617da623728e)。原版 Linux 暗色窗口的名称、来源输入提示实测约 1.18:1（取实际像素样本），虽然模态已打开，但提示很难辨认。将标签和占位前景与自适应背景配对，补实际键盘焦点边界，不改导入协议或配置写入。

在大窗浅色、720×480 深色的真实 NSH 无头 App 回放：Tab 定位输入、切换来源再取消，不提交任何 owner 命令，不改变已选配置；重开是空草稿。整套 **198/198** 通过（0 跳过），Nextest ID `c7824274-b6f7-4bad-90ca-638a6dc45d04`。这是键盘/行为证据，原生的修后像素另单独复验。

## 连接：暂停或已换代的旧行保持只读

源码 [`b6c74b624ab965af6d3ce8b309285ff728fd7f92`](https://github.com/zhugenanbei181/music-frog/commit/b6c74b624ab965af6d3ce8b309285ff728fd7f92)。暂停保留上次画面，但不准对冻结行断开连接。活动行操作前复核 Core 作用域、连接 ID 和启动身份。同一行一次派发，等同一 owner 实际移除后才确认；可恢复的拒绝在原行重试，换代后的迟到结果不出现在新连接上。

实际无头 App 三条路径覆盖暂停与 ID 复用、失败后重试及等待真实移除、同 ID/请求号的换代回执。整套 **201/201** 通过（0 跳过），Nextest ID `184b4081-6622-4608-9482-0b1a87327ee6`。未运行真实代理、VPN 或断开真实连接。

## 代理网格：按真实页身宽度布局

源码 [`eb85e424fcc6e8e701288212f97cb4368e4eb736`](https://github.com/zhugenanbei181/music-frog/commit/eb85e424fcc6e8e701288212f97cb4368e4eb736)。原网格半宽硬编码，390 宽仍把节点挤成两列。现在按实际页身宽度与共享规则排列，展开收起侧栏也会重算。组标题和详情仍占整行，列表/网格复用同一动作防误触保护。

运行真实无头 App：390 宽为一列、720 宽为三列、980 宽展开栏三列而收栏四列，owner 的紧凑列表仍为一列。四次点选都等到匹配作用域及修订号的 owner 读回。全套 **202/202** 过（0 跳过），Nextest ID `13656205-596a-4638-add3-bc85b3fc2552`。这些是布局与交互的无头测量，不充作 GTK 截图。

## Linux 原生窗口：两种尺寸的实际键入与读回

使用 Linux GTK 原生程序、私有 Xvfb 与真实 XTEST 鼠标/按键。在查询和导入字段的暗色像素样本上，搜索约从 **1.207:1 → 14.866:1**，导入名称和 URL 均约从 **1.177:1 → 14.866:1**。固定测试源码 [`da5bc6e90bd271f006cbbc41566d617da623728e`](https://github.com/zhugenanbei181/music-frog/commit/da5bc6e90bd271f006cbbc41566d617da623728e)；[像素、ELF 和逐项收据](evidence/nsh-native-import-080.json)。

1180×780 观察到 10/10 项，720×480 观察到 11/11 项，含 Settings 主体、配置筛选、用按钮清除再直接输入、导入名称和 URL、Tab/反向 Tab 的真实焦点及取消。在紧凑窗口两个配置靠实际滚动分别观察到，并非声称首屏能同时看到。取消前后活跃选择和合成 YAML 摘要一致。Linux 原生工具强制回环隔离，Mihomo 仅允许版本检查；没有启动 Core、调用用户 VPN 或访问真实配置。

复跑细节见 [原生窗口验收入口](../scripts/parity/README.md)。这批覆盖指定 Linux 路径，不是全面 UI 或发版认证。

## Slint 对照：修正 Profiles 与 Settings 的真实空页

这是一项独立路由修复，不改变底层。原版把共享导航的 `profiles`、`settings` 行标识误作 Slint 渲染键，两种原生尺寸都只见单色业务区。现在 Sidebar 和 Dock 通过一处 typed 导航适配得到正式页面键，活跃行 ID 与页面键分开。

源码 [`3cf71fdb50ee69af8211c501ecf9174e28449786`](https://github.com/zhugenanbei181/music-frog/commit/3cf71fdb50ee69af8211c501ecf9174e28449786)。定向 Slint Nextest **4/4**（35 个不在本筛选），run ID `e83df55d-3c25-4cb6-9340-78d927204382`；真实 Slint 测试组件覆盖 1180 Standard、720 Rail、390 Dock 的鼠标、Tab/Return 和主体像素。

[隔离原生结果](evidence/slint-native-navigation-080.json)使用 `f4f6f727be7ce2858d79f555001079b025d74fa0` 的实际 ELF；它与本源码只差测试夹具。在同一合成配置下，两真实尺寸均见到 Settings 的 Runtime monitoring / Network 以及 Profiles 的 Juniper / Redwood 主体，紧凑缩窗后仍保持。即时键盘可到达 Settings；这一候选的延时焦点尚不是通过，另作等值刷新修复。此记录只验路由，Slint 的其它筛选和导入未被算成通过。

## Slint 对照：等待 owner 回读不会丢键盘焦点

源码 [`e29ede007629ca29ff6f59cf9c4f0e291478b4b9`](https://github.com/zhugenanbei181/music-frog/commit/e29ede007629ca29ff6f59cf9c4f0e291478b4b9)。同内容的 owner 刷新不再替换侧栏或底栏的模型，已聚焦的真实控件得以保留；内容确有变化仍正常发布。相同 owner snapshot 的前后对照从重建两个模型、跳到 Home，变为保留两个模型、Tab/Return 到 Settings。这个回归在 Standard、Rail 和 Dock 验证了真实组件正文。Slint 全部库测试 **39/39**（0 跳过），Nextest ID `d27cfda0-55d3-407e-98d8-2d45ca4670d9`。

[同一 Linux 原生夹具的报告](evidence/slint-native-navigation-080.json)：1180×780 与 720×480 各 9/9，迅速 Tab/Return 仍为 6/6；点后等待 1.8 秒和按 Tab 后等待 1.8 秒，各从 0/6 到 6/6，均读到 Settings 主体。键间未截图或重调焦点，没有启动 Core、改系统设置或更改合成配置。这是已验证的 Linux 导航与焦点路径，不是其它平台或全量发版验收。

## cbb 之后：继续核对高频工作流

### 日志：清除筛选不是清空记录

源码 [`ebeab51a3315f27ba3438065ec5c20097920e53b`](https://github.com/zhugenanbei181/music-frog/commit/ebeab51a3315f27ba3438065ec5c20097920e53b)。新增局部清除入口；键盘 Tab/Enter 清除后，焦点回到查询，既有记录恢复，不向 owner 发清空命令。停用日志源、缓冲区为空、查询无匹配和正则无效各显示自己的状态，并保留可用的 owner 原因；级别仍等 owner 读回，跟随/暂停仍按原行为。

在 cbb 仅加同一组真实无头 App 用例，原有读回与换源场景 2 条过，局部清除、空/无匹配、来源状态 3 条真红（`87a8caa8-533b-4f3b-9fe0-03335b908907`）。三个红灯原样转绿，包含 5 条日志工作台用例的整套 **207/207** 通过、0 跳过（`45bc51b8-5944-43b8-8334-c00bc2f38a7b`）。原版 Linux 暗色真窗口日志查询提示的像素约 1.2:1；新版原生输入和焦点另外复验，不拿合成 owner 代替真实日志。

### 规则和同步：保留原规则索引，只用当前 owner 授权

源码 [`944d10ab36bab26ab8382bfa1580d17de64ec6b7`](https://github.com/zhugenanbei181/music-frog/commit/944d10ab36bab26ab8382bfa1580d17de64ec6b7)。规则页采用共享查找语义，规则、规则集和追踪有独立入口，原有提供者批量刷新流程保留。搜索保留原始顺序与索引；真实无头 App 过滤到第三条后操作，仍向合成 owner 发送原索引 `2` 并等读回，有限规则窗口也明确标注。cbb 真窗口对照看到 Slint 有查询而 NSH 原版没有；两边的离线配置没有发布运行中规则，实际规则数据来自合成 owner。

同步按钮在请求未终结时单飞，离开/键盘重进不重发。只对可重试拒绝开放人工同 scope 重试；主读回或历史读回失败时，不再用旧 payload 授权同步、备份、审阅、恢复或修剪。三个独立合成场景在旧代码实挂失败，替换后通过；`Completed` 不冒称已连接、已传输或已更新时间。cbb 的真实 Linux 两尺寸也核到 Settings → Sync 主体 → Escape 返回，未触实际同步按钮。

整套 **211/211**、0 跳过，格式、行数、导入、本地化和 CI 触发器检查通过。Nextest ID `441f3cc5-31cf-4071-8cbc-214e025b3763`；不代表真实 WebDAV、恢复或冲突处理已验。

### 订阅刷新：同一 owner 单飞，读回不等于再次下载

源码 [`21f9af18a8ac024adf9fe8dd0b5e1b951fa32f35`](https://github.com/zhugenanbei181/music-frog/commit/21f9af18a8ac024adf9fe8dd0b5e1b951fa32f35)。单条与批量共用单飞门，筛选或离开再进不会解锁未完事项；换 owner 即使 ID 相同，也不接收旧失败。只重试失败的那条或原批次。状态读失败只提供重新读状态，不重复下载；只在看到新版本时报告更新，终结后无变化不冒称更新。Slint 的卡片动作同样有按行刷新，本轮没改 Slint。

同本页命令整套 **215/215**（0 跳过，Nextest `0a649666-cc54-4ff2-b27d-19e33a5ef171`），加 `--test profile_subscription_refresh` 复跑四条。cbb 用同一合成 owner 的重进、复用 ID 换 owner、行与批量重叠三条真红。未实连订阅服务。

### 原生复验：日志局部清除、同步往返

[两尺寸复验与精确收据](evidence/nsh-maturity-080.json)。日志用 `ebeab51` 原生 ELF；两窗查找对比度由 cbb 约 **1.2:1** 到 **14.866:1**。实际输入后等 1.8 秒仍见 `cedar`；点 Clear search，重新见到占位；没有点回输入框便收到 `willow`，再清除成功。未点 Clear logs，未操作真实记录。

同步原生只验 cbb Settings → Go to Sync → 实际页面 → Escape 返回，两窗均见 Last sync 和历史区。对应版本的 Slint 真窗口可打开 Shell/Details 看见 Go to Sync 文本，但所点条目未打开同页；没点可能触发外部动作的其他按钮，不以此断言 Slint 完全没有去往同步的入口。两者都未实连 WebDAV。


### 规则集：单条不重复提交，也不误操作新版清单

源码 [`1c89f2c207ea4393b70d9813939bfaee6faeca0e`](https://github.com/zhugenanbei181/music-frog/commit/1c89f2c207ea4393b70d9813939bfaee6faeca0e)。搜索框补可见标签和局部清除；清除后焦点回输入框。单条刷新会列出具体目标，与批量共用待处理状态；清单修订或 owner 变化时旧确认失效，失败只允许重试当前这条，收到终结而尚无可信读回时仍显示等待。

独立回归在原版让第一笔 West 刷新保持未终结，再点同一行，实际采到第二笔同 scope、同修订的命令。新代码同样回放不会多发，数据仍 Loading 时也不报完成。`--test rules_provider_refresh` 和 `--test rules_search` 复跑单条、过期、拒绝重试、键盘恢复与索引，旧批量回归仍在全套。

同本页命令 **216/216**（0 跳过，Nextest `a2feba77-efe4-441a-aec7-27867a90275b`），格式、行数、导入、本地化、CI 触发和测试政策均过。规则集请求只到合成 owner，没有下载真实规则集。

### 订阅设置：隐藏已存地址，同一 owner 的有效读回才可写

订阅设置不再把现有 URL 或 ETag 填入可见字段。显示严格核过的 `scheme://host[:port]/…`（不含账户、密码、路径、查询和片段）或无来源/已配置提示；新值使用空的遮罩输入。取消或换 owner 丢弃草稿；同 ID 不继承。失败不把原始 URL 写进可见报错。

只改频率时，空替换框不会清除原地址。保存整套日程的现有命令仍携带当前 Ready 行的原值；`Empty`/`Failed` 即使夹有旧行，也不准写。其他请求设置使用各自命令。无头回放只用合成源和 owner，验证取消、设频率、换 owner、拒绝后重试和可信读回，未实连订阅。

cbb 仅加同组测试：旧版真实预填完整地址，并且同 ID 换 owner 后原草稿仍可点击提交，这两条按实际行为失败。复跑入口加 `--test profile_subscription_settings`；来源候选的 authority 验证另有独立库测试。

源码 [`b13dd80c019f828b199b561aafc5dc428e436d69`](https://github.com/zhugenanbei181/music-frog/commit/b13dd80c019f828b199b561aafc5dc428e436d69)。同本页命令 **221/221** 通过、0 跳过，Nextest `30820d0c-0c25-480d-84c6-63626058c47e`；格式、行数、导入、本地化、CI 触发和测试政策也过。

### 当前已实测到的边界

[规则与设置两尺寸原生明细](evidence/nsh-maturity-080.json)。原生实际操作版本 `aa16f6b4cc1106c2e1d90fb1671246df2c94dcf9` 与上述源码只差两处测试选择器，重编 ELF 逐字节一致（SHA-256 `9f020cb2f893b321ba510dad8c9451389e577abcd68eba101b0925d23eaf2fba`）。

- 1180×780、720×480 均真实打开 Rules。可见标签与占位抽样 14.866:1；实际 `cedar` 保持 1.8 秒，点局部 Clear 后无需点击输入框即可输入 `willow`。基线 cbb 的 Rules 没有此输入入口。
- 两尺寸在现有合成本地 Juniper 配置打开订阅设置，实际看见无来源摘要和空替换框。紧凑窗需滚动正文才能点字段。输入无效哑值仅出现遮罩及本地检查提示；两窗都未保存，设置、配置和活动选择保持不变。保存有凭据 URL 的脱敏和旧 owner 状态由合成宿主回归验证，非真实订阅。
- 不记作通过：真实规则集、实时日志源、外部订阅、WebDAV 实际传输/恢复/冲突、Windows/macOS、Android/iOS 真机与 VPN、独立 CI、全量 NSH/Slint 等价。上述限制没有阻塞已复验的 Linux 操作。此次只改 NSH 与其可见文案，未扩到 Slint 或底层。

## 续轮：NSH 导入正式原生复跑

正式入口源码 [`77853a17119cd380d97ab763270823724916c752`](https://github.com/zhugenanbei181/music-frog/commit/77853a17119cd380d97ab763270823724916c752)，在同一入口加 `--scenario nsh-import`，可用 `--observe-timeout` 调每次画面和 OCR 观测期限，详见 [原生复跑命令](../scripts/parity/README.md)。首轮标准窗的 OCR 超时只算未观察；新版让该参数下传给捕获和 OCR，限制 OCR 一线程，再重新跑两窗。

产品另从固定 `24d14ab56444e1889223e2d9d5e570dc0f24d535` 隔离离线构建，ELF SHA-256 `790493e64314aba87a04013517ae066283f48899b3827731d08781bf7b14a8f8`。runner 使用既有二进制参数，原始收据如实保留该绑定方式；构建与运行时哈希独立核对相同。

正式复跑退出 0：1180×780 **8/8**，720×480 **9/9**。实际打开导入，辨认两个标签和占位；输入合成草稿，经 Tab/Shift+Tab 回到正确字段，点击取消。两个合成配置、已选项和文件指纹不变，没保存、连接真实账户、启动 Core 或访问公网。定向 Python **15/15**；扩量套件仍是旧版已有的同五个网格静态失败，未将全套或两产品视觉认证记作通过。

[固定原生收据](evidence/nsh-maturity-080.json) 的 `nsh_formal_import_runner` 给出两尺寸逐项结果。

## 续轮：NSH 本地历史刷新可重读，不重复请求

源码 [`34aae2c65ba6f36759bd3977a33606830ded038f`](https://github.com/zhugenanbei181/music-frog/commit/34aae2c65ba6f36759bd3977a33606830ded038f)。历史刷新按钮靠近历史状态。一笔本地 `LoadSnapshotHistory` 未终结时，重复鼠标/键盘动作不会重提；只在本次 scope 与活动配置中接收结果。可重试拒绝在原处呈现，不再只有短暂提示；等待当前 owner 发来有效历史，不用旧 payload 或回执拼成新行。没有更改、恢复或修剪真实快照。

仅给 cbb 之后的固定基线 `24d14ab` 加测试，实际第二次点到按钮又发出第二笔同请求；另一个场景原版本虽然有全局提示，却没有就地反馈/恢复入口。旧 Nextest `02573729-a2c3-461a-90d1-ebe91feab00b` 两条真红。运行本页同一命令加 `--test pilot_sync --test rules_search`：固定候选 Nextest `66710b49-1fbf-4d48-8880-aaa5c69b4d1b` **6/6**，0 跳过，包含规则原索引与空态/清除回归。合成 owner 写入通道，无 WebDAV、磁盘归档或独立 CI。

## 续轮：Slint Settings 分出真正的同步入口

源码 [`41d860a8de6cc489ca66b1aacedfcad2cce6bdfb`](https://github.com/zhugenanbei181/music-frog/commit/41d860a8de6cc489ca66b1aacedfcad2cce6bdfb)。原 Settings 合并行实点进 Doctor，不等于 Sync；现在诊断独立保留，同步行走 typed 路由，不会触发同步。打开即显示已读 owner 正文；Return 用已聚焦的返回控件回设置，再按 Return 可从恢复焦点的同一行重进。

旧版仅加回归 `3fb6046`，Nextest `a112252b-f243-4373-9164-d58c022c69ab`，旧导航红、Shell 预览回归过。修复用实际 Slint AppWindow 软件事件在 **1180×780 / 720×780** 点击和按键、检查正文像素与 owner 更新，Settings 导航/重返零 owner 命令。实际复验源码 `a5546c38ebcabbbd951ea3863e9476fb373daf59`，与上面的 Slint 树逐字节相同；差异仅 NSH 本地历史及其测试和记载。Nextest `35ff937d-b1bf-4c8d-a6a5-f5697d442710` **2/2**，0 跳过，入口 `cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --test sync_navigation_tests --build-jobs 1`。

Shell 的 Details 仍把 “Go to Sync” 显示为无动作的事实；其通用 Confirm 在合成 owner 里仍只是原有的 `UpdateSetting(command_palette)`，不是跳转或同步。此次不主张 GTK 原生、720×480 的同步页滚动、真实 WebDAV、备份恢复或全产品等价已验。

## 续轮：NSH 网格与紧凑列表切换只提交一次

源码 [`63ee09d75ad6a99e6dfe4995276277d37d4ed42c`](https://github.com/zhugenanbei181/music-frog/commit/63ee09d75ad6a99e6dfe4995276277d37d4ed42c)。实际按钮连续点时，第二次不重复提交同 scope/revision 的 `SetLayout`；终结回执只改变等待提示，等 owner 发来新布局和修订才切换画面和解锁。拒绝仍保留旧形态并允许原动作重试，上一 Core 的迟到拒绝不会污染新 Core 的等待。其它偏好操作不算本片范围。

固定未修源码只加鼠标测试时，双向切换都带正确修订且不提前换形态，重复点却实际发出第二笔（Nextest `9fcef69d-7be8-438d-a5ef-f22b69c411f2`：1 过、1 红）。这是独立于旧 Python 判式的问题：旧判式要求内联表达式，但生产已改用更严格的 Ready/CoreScope helper。新判式验证该 helper 与 revision 接线，并保留对绕过及缺 Ready、scope、revision 的负突变。

固定 NSH 复验 `b32460385cb17463bd2ee9ee7d5be6c3fa2d2fd3`（与最终 NSH 树一致；其后合入的仅 Slint Sync 和记录），Nextest `94a0edb3-d157-4032-8dd3-da7db65eb254` **12/12**，0 跳过。可在本页命令加 `--test proxies_layout_intent --test proxies_grid --test pilot_sync --test rules_search`。最终合拢的 parity Python **140/140**，旧的五个 GridFormOwnership 静态红均消失；不算原生像素或跨平台验证。真实 App 回放仅使用合成 owner，未切换真实代理。

## 续轮：Slint 实际配置卡片的订阅设置不显示原地址

源码 [`efc4e42c4dfd553305e9bbbe71696ac28746c74c`](https://github.com/zhugenanbei181/music-frog/commit/efc4e42c4dfd553305e9bbbe71696ac28746c74c)，改的是 Profiles 卡片 → 订阅设置的真实 sheet，不是备用页面。原链接不进入输入框；合法来源只显示安全的主机摘要，替换框默认空且遮罩。纯改名只发 `RenameProfile`，不携带地址；显式替换在提交时保留 owner 最新更新周期，不附带刷新。取消销毁草稿；旧 owner、失败读取和不匹配的行在 UI/worker 层拦截，旧回执不会关闭新面板。

旧源码只加真实软件窗口回放（`a3b1fc69`，Nextest `a256e9d0-0cb7-4070-adec-14edc5bd27d6`）0/5：已有地址预填、取消后仍有旧草稿、纯改名未用不带 URL 的命令、同 ID 换 owner 和失败读回后仍路由写请求。写请求只送到合成 sink，没有实存或联网。

新固定源码 Nextest `9dbb9f7a-bab4-422b-91f7-81ba745533d0` **27/27**，0 跳过，其中 8 条真实卡片/worker 测试均通过。用 `cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1 --test subscription_settings_sheet --test age_credential_tests --test profile_catalog_action_tests --test sync_navigation_tests`。真软件窗同长度不同字符呈现同一组遮罩像素；不是实际远端订阅、原生窗口或系统 IME 认证。组合操作原契约不保证原子提交，不由此推断取消会撤销已经提交的写入。

## 续轮：加载合成内容的规则页，两尺寸实际缩小列表

此前的停核产品烟测只证明能键入与保留焦点，不能证明有规则时的结果。既有真实 Headless 回归在 `24d14ab` 重跑 **1/1**：`infiltrator-nsh::rules_search::mounted_rules_search_preserves_original_order_index_and_query_across_sections`，Nextest `eb6fd7ac-e238-48ba-9cdb-ed3a37ddd1f5`。

正式工具与夹具 [`b5cd59b621a943e43ea77d10ea818b779a9ba0f9`](https://github.com/zhugenanbei181/music-frog/commit/b5cd59b621a943e43ea77d10ea818b779a9ba0f9)。它用测试专用 GTK example 给生产 NSH App 提供三条已加载的合成规则，禁止用它代表正常产品 owner。物理运行的输入树与 [可检出夹具 `cd12dacbb2e1470e6db0764023437de67f295d28`](https://github.com/zhugenanbei181/music-frog/commit/cd12dacbb2e1470e6db0764023437de67f295d28) 相同，实际 ELF SHA-256 `dbc4fa219c997bca3595cf3f06bf2c59cb072f3f9f3be371641d1f529540fa30`。

1180×780 和 720×480 真实 GTK/XTEST 各 **6/6**。原三条 Juniper、Redwood、Willow 顺次可见，实际键入 `No-ReSoLvE` 仅保留原第三条，`stonewall` 明确无匹配且三条都不在；实际 Clear 恢复原顺序。两窗分别读合成 owner 39/28 次，两窗均零写入尝试。未运行真实内核、外部规则或 VPN。本批只验证匹配、空态和清除恢复，不验证高亮或两产品视觉等价。矩阵里的完整高亮项仍单独待证。

[官方复跑入口](../scripts/parity/README.md) · [两窗收据](evidence/nsh-maturity-080.json)（`nsh_loaded_rules_synthetic_gtk`）。全套 Python parity **144/144**；守卫未新增自动触发工作流。

## 续轮：NSH Sync 只读区分本地加密归档状态

源码 [`557545296736b9c76792ed9f558a5bdc090263b8`](https://github.com/zhugenanbei181/music-frog/commit/557545296736b9c76792ed9f558a5bdc090263b8)。归档 owner 明确发布已观察或未接入；旧 wire 无此状态时视为不可用。只有当前 Core 作用域匹配且明确来自本地成功导出的回执才显示已确认，不能拿 WebDAV 的 Ready 或默认 Idle 代替观察，换代也不补签旧回执。页面不展示原始路径、错误或历史文件数，不提供导出、恢复或密码入口。既有归档内容、加密和恢复范围未改。

旧版只加两条真实 Settings→Sync 测试，均实际进入原页面并确认零命令，但没有这项只读状态。合成 NSH 回放固定 `fc6dfdf670ee32b953794521e68bf68e1d09decd` / Nextest `c6c2b07b-256a-4238-85f1-a1eb1d2ad8bf` **10/10**，0 跳过（`--test sync_backup_observation --test pilot_sync`）。

共享层用 `0b36f50ecbcb769240343f629d53a7b39713cbe7` 定向验证旧 wire 缺状态和 NoArchiveIo 下本地成功回执的精确作用域，各 **1/1**（Nextest `7da3cdd7-8bd1-4960-8f80-e33a059cc88c`、`8bd0f31a-1965-4c23-803a-7f05252c421d`；其它测试有意过滤）。实测范围与最终代码、契约内容一致。没有读真实配置、创建归档、联系远端或验证恢复。

## 续轮：NSH Rules 标记原文本的匹配片段

源码 [`3a64e465d703496275f12c996d3bdce8bdcba8ac`](https://github.com/zhugenanbei181/music-frog/commit/3a64e465d703496275f12c996d3bdce8bdcba8ac)。同一段原文仅匹配部分着色加下划线，从主题填色派生有对比的前景。不改变字面匹配、ASCII 大小写处理、无匹配状态或规则原索引；不是正则或 Unicode casefold。无查询/清除后不再有匹配样式。

实际无头 App 输入带字面加号和大小写变化的查询，读到包含中文和非 BMP 字符后的两处精确 UTF-16 范围。旧代码可筛选但两处均无样式（Nextest `62089f78-d3ee-4fef-aad6-572fbfa4c36a` 真红）；首版有跨度但前/底色的对比未到 4.5，因此没有推，改过配对后才验证。

固定实测 `8de6324a2372ded10478fb9fe5462525b2bf3a1b` 与最终 NSH 源/测试和共享契约树相同。Nextest `ca6b08d8-6990-436a-b967-a65520c2089f` **16/16**，0 跳过：`--test rules_highlight --test rules_search --test rules_provider_refresh --test pilot_routing`。确切跨度、颜色对比断言与筛选/空态已通过；原先两尺寸 GTK 收据仍只证明筛选结果，本条没有冒充原生高亮像素或 Slint 高亮已验。

## 续轮：Slint 窗口的 Ctrl+K 打开命令预览

源码 [`4d0fed018d8146c183f3dfbb8206381717f238dc`](https://github.com/zhugenanbei181/music-frog/commit/4d0fed018d8146c183f3dfbb8206381717f238dc)。桌面标题栏已有的 Ctrl+K 用共享默认绑定接到真实窗口，打开预览并聚焦查询，不确认运行任何条目。真实 Rules 搜索、脚本字段和多行 YAML 保留自己的输入焦点、选择与换行，普通键和其它组合也不被当成 Ctrl+K。

旧版只加同一 WindowEvent 回归（`3efb836c` / `49faf8ea-e367-4de0-b4f3-0044647e89b0`），实按 Ctrl+K 仍停 Home；输入保护用例通过。新版实测 `c0f4b2dcf462b7b80150832d5ed570112b31c25b` 的 Slint 与依赖树与最终源相同，Nextest `572f047c-fb9c-4cb8-b799-9c8aaf046949` **12/12**，0 跳过。1180×740 / 720×740 实际软件窗口事件打开预览、直接键入、收到 owner 快照后仍能继续输入；快捷键场景零 owner 命令。入口加 `--test window_key_palette --test sync_navigation_tests --test subscription_settings_sheet --build-jobs 1`。不等同操作系统全局快捷键或真设备 IME 验证。

同时已在 `b7ab07156b7fbbc09368d77067e2d5f488170708` 离线复跑本页的整套 NSH 命令，Nextest `bcbaeb82-7468-4b0e-83ad-ebb6165d7a1f` **234/234**、0 跳过。这是 NSH 包全套，不等于 workspace 全量、其它平台或独立 CI。

## 续轮：GTK 规则高亮的实际像素对照

同一个产品规则页、同一个三行合成 owner、同一个 opt-in 工具 [`be8f0168eb652902195c3203bc971c966bc194ef`](https://github.com/zhugenanbei181/music-frog/commit/be8f0168eb652902195c3203bc971c966bc194ef)，真实 GTK/XTEST 对比旧与修后。用 [Rules 复跑说明](../scripts/parity/README.md) 增加 `--check-highlight`；修后 [夹具源码 `3150043bebfdb85b4c0f837e994cd6e7a0a7b7ff`](https://github.com/zhugenanbei181/music-frog/commit/3150043bebfdb85b4c0f837e994cd6e7a0a7b7ff) 的树与实际编译的本地 fixture 一致。

旧版在 1180×780 和 720×480 都 **8/9**：已正确找到匹配字样，但仍是原来底色，唯一未过为片段着色。修后两尺寸 **9/9**：只在匹配字范围出现填色，邻字同位不变，实际字墨对填色 **6.306:1**，Clear 后原像素与原顺序恢复。两端所有回放均零写入尝试。这与之前只验证匹配、空态和清除的原生收据分开。

工具定向 **25/25**。[正反收据](evidence/nsh-maturity-080.json) 的 `nsh_rule_highlight_gtk_synthetic` 含两套像素指标。仍为测试专用 owner，没有运行 Core、外部规则或 VPN，不代表 Slint/其它平台或整个产品视觉等价。

## 续轮：Slint 历史读失败后不留下旧恢复入口

源码 [`e02cf65d9d152632473fbf61a94cf1d5dba46d74`](https://github.com/zhugenanbei181/music-frog/commit/e02cf65d9d152632473fbf61a94cf1d5dba46d74)。实际 Settings → Sync 在合成 owner 发布 Failed 且仍附旧历史时，旧版虽然显示失败，还留着可操作的旧行。现在列表和发起恢复审阅时的目标解析共用当前 owner 的 Ready 条件；恢复到同 scope 的 Ready 后，正常行重新出现。仅历史失败不锁主页面已 Ready 的 Sync；主读回失败则不能从这批旧事实发起 Sync/备份。

旧版只增回放 `a2de9317`：Nextest `f8a6f8f1-0528-4299-9284-0222d9bb924e` 2 过、1 按上述真实旧行为失败。新版 `4a33ae335854a706650f48dbaece19c979a115f4` 的 Slint 源/测试与最终代码一致，正式 Nextest `bde38fcb-c4ed-4b77-a2c1-9a803082bc03` **5/5**，0 跳过，含键盘回归。入口 `cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --test sync_navigation_tests --test window_key_palette --build-jobs 1`。

这里只验证合成 Failed+残留行时的控件和新目标资格，未触实际 Restore、Prune、Sync 或 WebDAV。不改变已独立建立的恢复审阅及其后端再验证，不把旧可点击行描述成真实磁盘误恢复。

## 续轮：NSH 桌面可按键打开本地页面预览

旧树 `4c44e56` 只加入同一组回归（冻结 `30a2c641f11871487131f49dac32857b7de7309c`）；真实 mounted App 在冷窗口收到 Ctrl+K 后未挂载页面预览，而原 Rules 普通输入和合成预编辑保护通过（Nextest `7746a76f-1f9a-44b8-8494-4bdbaf88b880`，1/2）。

程序 `c8f7398e444c592cb8051e9bf413738c42d0f7a1` 加入桌面 “Search pages” 入口；默认主修饰键+K 在不编辑时打开。预览只从共享目录展示当前语言的类型化页面项，可以输入、筛选、退出及恢复原触发按钮，不列未授权类别、不能执行命令或操作 owner。固定已测 `272bea291364437ecc9ea0187c47633e9cdb11f5`（与程序提交仅另一批测试夹具的三个等价导入不同）；合成 owner 和 Linux Headless 挂载的原始回放验证冷键、筛选/空态、Escape、Search 回焦、Rules 输入与合成 preedit 及既有 Back 回归 **9/9**，0 skipped（`58040d11-ef9b-48ab-8569-9d82552906f2`）。回放观察到零 owner 命令。当时请求两个尺寸，但未核对实际主窗口，不能算两宽（见后续尺寸更正）。没有把结果点击跳转、物理输入法、GTK 实窗或移动端计入此轮。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test navigation_preview --test pilot_workspace --test rules_search

## 续轮：NSH 配置行内重命名只接受当前 owner

固定旧程序 `4c44e56` 加纯合成回放 `c0da714f0451953184b161f7955fd691ccb70cab`；实际使用两个同名条目，进入真实行内 Rename，再点 Save。三条均复现（Nextest `ef372ddd-8727-49e2-b3c8-48fb63fc0641`，0/3）：同 ID 换 Core 后 A 的旧草稿进入 B 的提交队列；首次终态未返回时第二击再排一条；owner 还发布旧名称时，单凭 Completed 即关闭了表单。

修复 `dc0d4a228ad834126afbd4594ca61d37e0137895` 把草稿和提交锁在选中条目的 ID、渲染时的 CoreScope、已观察原名；快速重复保存不再多发，拒绝保留草稿并可重试，只有匹配 owner 的 Ready 新名读回才能结束。切换后迟来的旧响应不改新草稿。固定测试树 `2a4b308bfe07440ad505a0d05686121958e1daaf` 上配置列表/订阅三组 **18/18**，0 skipped（`615a57f7-8960-4d21-915b-e050eef7690e`）；只使用 mounted NSH 和合成 owner，没有真实配置、账号、订阅请求或原生窗口。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test profiles_catalog --test profile_subscription_settings --test profile_subscription_refresh

## 续轮：NSH 页面搜索结果可以实际打开本地页面

只读预览基线 `d3dfaa4` 加回归 `a26fceb51d89303038a9b6f5f70a3d4da136f630`。真键盘已打开搜索、排除 “Restart Core Service” 并看到 “Go to Logs”，Tab+Enter 后却没有 Logs 正文，定向旧例 0/1（`cff5945e-ca54-4418-b78e-13f948ddcf7b`）。

程序 `1f065f72953d85b3c5f8ebb3c2a711a5a7a895f0` 只把允许的类型化本地页面变成按钮，由导览堆栈打开；不显示非导航条目，输入中的 Return 不替用户跳转、无任意命令执行。固定树 `fb662c502906ff214c6090000931a3661d65f023`，实挂 Linux Headless：实际 Tab+Enter 打开 Logs 正文，指针打开 Profiles；旧 Alt+Left 回到 Rules、保持原搜索文字，焦点回到原 Search 入口可继续使用。合成 owner 观察零命令，窗口编辑/预览与既有 Back 回归共 **9/9**，0 skipped（`c8159047-8a39-44f1-bd61-6ad4f075ee3d`）。当时两个尺寸仅为请求，此原回执不算两宽；实际根框见后续尺寸更正。不算系统级热键、原生 GTK 窗口、真 IME 或其他平台。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test navigation_preview --test pilot_workspace

## 续轮：搜索实际看到的完整连接端点

旧程序 `d3dfaa4` 加同一桌面回归 `935a27f2841853d46446aa408a8a55cc446d6e44`，三个合成连接原来都可见；在 NSH 真实挂载控件输入已显示的 `west.fixture.test:8443`（不同大小写、带首尾空格）后却显示 0/3，定向 0/1（`abd855d3-8cca-49c6-9f91-98454552ed42`）。原因是原共享过滤只匹配独立元数据字段，地址与端口只作为两条匹配数据。

修复 `0069ff4a35d2b5e2c4a8c7a6a55e1fad297e9d09` 将已有的完整显示端点匹配交回同一个共享列表过滤，而不是为某一 UI 额外加一次命中。固定树 `6b0d6f7fe8d706fbf22d536856ed670bd3b63155`：桌面 NSH 实际输入得 1/3，目标保留，相同主机错端口和相同端口错主机均消失，owner 零写，**1/1**（`b677ec94-d3e5-44b7-b3ce-28405feef70e`）。两界面共用模型的应用层定向 **3/3**（`91520cb3-bad2-4f3d-8597-848b90378369`，其余 723 未选），也核对括号 IPv6、原有 IP/进程字段、计数与排序。不称 Slint 已原生实测这条搜索或界面已渲染高亮，不访问任何实际端点/连接。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test connections_endpoint_search
    cargo nextest run --locked --offline -p infiltrator-application --no-default-features --lib -E 'test(connection_search_presentation_tests)'

## 续轮：NSH 删除配置确认不跟着新条目改变

旧程序 `0f3c386` 加合成 UI 回放 `263f4f701c9d9a093cf4aa2aaa2053ad48c751f6`：取消零命令。另两例在实际按原确认控件时复现，换 Core、同 ID 后说明被改写并投递给替代假 owner；首个确认终态未回时，重复按又投递一次（`d10e1e1d-59e1-4f3c-a0ba-1dd81b320b96`，1/3）。没有删除实际文件，不用此结果断言运行时可越过 active profile 或持久状态守卫。

修复 `4f640c262576e57a9a2e32298fbeeebd9f48fc8a` 保持确认文案为原条目，在可观察条目 ID、名称、作用域和已见工作区身份失效时退役；一次确认只发送一次，拒绝可重新确认，只用 owner 名册的权威读回结束。固定实测 `982bf6f394efdc0f990d93d5b14778d61e642a01` 与程序仅独立连接搜索批次不同，配置/订阅三组 **23/23**（`33797b75-799d-4f1c-b87c-2670c285b300`），取消/旧确认的假 owner 计数在校验前也为零，拒绝重试才增加一次。这只验证合成端口，不改共享删除权限，不对真实账户、文件或其他平台称通过。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test profiles_catalog --test profile_subscription_settings --test profile_subscription_refresh

## 续轮：Linux Slint 原生窗口实际复验快捷键与输入焦点

[同一次完整实测回执](evidence/slint-palette-native-080.json)（SHA-256 `0da1d332e6606fa38a169c25d0d379f57b8014e86e96556870573c968d317551`）。固定产品 `4c44e56099b7386bf70f1dcc1e09794c22788233` / 树 `8996eebe05feb0d92d6cac2c68aaa3aabb3d20d5`；用默认桌面特性离线锁定构建，ELF SHA-256 `2a89d547b464aabe104a93e843a48eb69b9595acd9a5fcb0f61a49ea11f963f4`、BuildID `1b5192b890a05afff831057b2cb0a2f495cbfd49`。驱动 `935e2dd7a6756e76b0467a2662d6a46c45708917` 的 `native_interaction_smoke.py` SHA-256 `746a1024662004e75e6e2b42c8eeb17f9346050d1dccdcc09614b606f0086358`；合并后 parity 工具单测 **155/155**。本回放用明示 ELF，驱动没有装载 Cargo 依赖归档清单；产物和源树关系由独立的固定树构建与 ELF 摘要核对。

实际 X11/XTEST 1180×780、720×480 各 **7/7**：在无预览的 Lumen 标记处验证闲置，实际 Ctrl+K 打开独立面板，立刻键入 `cedar`；再真点 Rules，键入 `maple`，Ctrl+K 保持原页原字，不重聚焦续打至 `maplefir`；两尺寸私有合成配置和当前选择摘要未改变。按实际窗口宽度、Rules 重新绘制与专项输入裁区判断，早前漏识别的同一原生帧未被记为产品失败或拼进本回执。只在认证私有 Xvfb、回环和 seccomp 下，未按 Confirm/Refresh、启动内核、使用真实账号或站外服务；不代替实际 owner 命令审计、其他系统、真 IME 或界面等价认证。复跑见 [parity README](../scripts/parity/README.md#单跑-slint-命令面板快捷键)。

## 续轮：NSH 确认断开全部连接，窄窗重试仍能点击

同一桌面挂载夹具直接核对实际根框，固定旧 `01c34b7ab9eb7014f5fbb59c70906fc0f4b6cef5`，Nextest `712f9c97-e8cb-4608-90f9-e75db09b2b28`：2/7，其中四条在 1180×780/720×480 的实际控件首次点击就投递 CloseAll；真实 390×844 逻辑桌面里，长合成拒绝让 Retry 宽为 1463pt、溢出 390pt 的正文。早期未量窗口的旧夹具主根/子弹窗尺寸不一致，不能计作真实 1180px 的产品回归。

修复程序 `6c1ac54bcbd18784af1cdc2723a30488d921cfd9`：点击 Close all 先打开不提交的确认；真实 Cancel、Escape、默认 Enter 均不提交，只有明确确认发一次带原 CoreScope 的请求，暂停或换 owner 退役旧确认；失败可重新确认，受理后等待当前 owner 活动行确实变化。独立的单条 Retry 受实际内容宽度约束，真实 390×844 桌面仍可点击并走原有重试。固定树 `9f74fb96ce01ae443bd077d1c03230975e2edac4` 的原有关闭/暂停与新确认整组 **7/7**，0 skipped（`9b769cc5-99ce-4250-92c7-0773049077d9`）。上述尺寸来自 mounted Headless 布局根断言，不是截图/请求值；全用合成 owner，未断开真实连接、开 VPN 或比较其他平台。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test pilot_connections

## 尺寸更正：NSH 导航重放须测主窗和预览窗

上面两个旧回执的动作/零写结果保留，但不能用早启动的 resize 请求证明它们已在两种实际尺寸进行。原启动时序只加布局观测（`978b94c42fe7e896ca4a5da043bb577a267d221f`，`828839e3-40f7-4dff-b0bc-d8634aa6d48d`）确认：两个场景的外部主窗都为 **390×844**，子预览才是请求的 1180×780/720×480。两例动作走完后只在精确根框断言失败；原 Rules 输入保护通过。

测试修正 `6c3393aaa94d71dc2216c3cf072c448e4bbd8205` 在主窗挂稳、owner 已读后 resize，验同一主窗根框；打开时再验预览根框，两尺寸都必须与请求相同，才接受原来的真实手势、焦点和零命令断言。不改生产导航或窗口 API。固定验证 `3a9759034d679b838182ef1066e11ac57e7278d7`（测试与导航程序字节一致），两真实 Headless 布局及 Workspace、Rules **10/10**，0 skipped（`222d90f0-2a5c-46c0-8866-5e39cd41ec2c`）。它不代替 GTK/XTEST 实窗、真实 IME 或移动端。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test navigation_preview --test pilot_workspace --test rules_search

## 续轮：NSH 本地导航和编辑保护的真实 GTK 两宽

[同一次完整的原生回执](evidence/nsh-navigation-native-080.json)，SHA-256 `b805c0a04244cf8bdd96923e61ef79b59d1ef3bbfa705369235c122b848bd5ea`。固定同一 NSH `App` 的只读 GTK Rules 测试夹具：`0f3c386029eef8532d35407450b47f8351e4658e` / 树 `148daa553df18e4fc040ca0b79edc113e2f3a830`；锁定默认特性离线构建，ELF SHA-256 `7f1934befed27a705b70cf8d158cef28e23f3c9c4e4a93965b55bb90b5e2b9d2`、BuildID `dce422f474a7ed1f11e438c33dece286ddf9550e`。驱动 `04738c7880b0571bab8df43f8a1b6300f3fe3c27` 每个依赖摘要在回执内，与已合并的 Slint 通用脚本一起再跑。合并工具全套 Python **164/164**。

实际认证私有 Xvfb/GTK/XTEST 的 1180×780、720×480 各 **7/7**：冷 Ctrl+K、直接键入且只留对应结果、Tab+Return 打开真实 Logs 正文、Alt+Left 回到 Overview 和原焦点；指针再进实际 Rules，原输入内 `will` 经 Ctrl+K 后不抢焦点，直接续成 `willow`，滚动后的规则行证实只留下原 Willow。独立合成 owner 账本各读 38/26 次、写入尝试均 0。实际窗口几何不同于此前 Headless 旧回执的请求值；不把任何前轮局部观察拼成本轮。未启动真实内核、访问外部规则/账户、开 VPN 或物理系统输入法，不是完整的跨端验收。复跑见 [parity README](../scripts/parity/README.md#nsh-原生窗口中的本地页面导航)。

## 累积回归：删除入口的不可用状态、NSH 全包与 Slint 定向

首次全 NSH 桌面软件回放 `d92e8f9b6bd…` 为 251/252（`bd54f8cb-7228-4884-b386-955162ff94ba`）：原目录回放提供 Ready 列表但没有 CoreScope，不再能打开删除确认。应用正确拒绝无作用域，但按钮仍可点且无反应。旧代码只换同一合成回放后，有效 scoped 的真实打开→取消零写，缺 scope 的可按状态是唯一失败（`4258a9f2-540c-4713-8151-13df987211b6`）。

程序 `d24b6a3e80d58d8b145f54be65f56677dc71ada1` 在打开入口使用当前 Ready 与渲染作用域来显示禁用，保留确认时的旧 owner/目标校验、删除权限及并发闸。两条定向实际操作都过（`8b8c0cf4-b062-4e58-8efd-32708ac11387`，2/2，4 未选）：有权威作用域仍可打开后取消，不提交；没有作用域时按钮可见、禁用、实际按不进，不提交。固定实测 `ed4134fa5464fb515709d579b9de0eed3c9a83cf`（`crates/` 与程序提交逐字节一致）全 NSH **253/253**、0 skipped（`5f9667e3-c33f-476d-8eef-56171b487cd3`）。没有删除真实文件。

独立 Slint 软件测试固定 `f9e55708cb029ab15fc1190d733a50f7e287a498`，配置、共享搜索、连接和日志、Sync 与窗口键盘六组 **47/47**、0 skipped（`e49ad520-0517-4cad-86fd-e99b160c9158`）。两组本地隔离、离线和合成 owner 结果不是 GitHub CI、真机、真实内核或全平台验收。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
    cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1 --test page_search_business_tests --test connections_and_logs_tests --test sync_navigation_tests --test window_key_palette --test profile_catalog_action_tests --test profile_scenario_tests

## 续轮：NSH 返回列表后保留同源未提交 YAML 草稿

固定旧回放 `f510028a1abff7ca428a35b5e02baf7b09ab4f68`（`1b8705df-a4f9-41ad-8723-db16db7cbb2a`）从真实配置行进入 Editor，在实际 YAML 控件加入合成注释、确认显示未保存，点 Back 回 Profiles 再开同一行；只记录两次同 ID 读，却恢复成原文，旧 0/1。

修复程序 `285c75d764d884e6178533bfeb328a12c33253ac` 只为未提交的 Document/YAML 保留进程内副本，必须是同一个 host、完整 CoreScope 和已验证 Ready 的文档 workspace 才回填；同 ID、同 workspace 但换实际 Core 激活，不继承旧草稿。显式放弃或开始提交会清掉对应未提交副本；不缓存授权解锁、不落文件、不截断大文本，不能保留时明确提示。限 8 份、每份不超过 1 MiB。Save 手势下先捕获提交的 host/scope 再入异步队列，避免晚取新 owner；不声称已覆盖真实保存、待定提交跨页恢复、无作用域保留、应用重启、Mixin、脚本或跨端验证。

固定树 `a027b312814e12a0403b6523579ae10baa46a308`：实际 Back→重开恢复、真正放弃后无旧稿、同 ID/同 workspace 的新 scope 不继承；合成 owner 只记录限定的文档读取（零写）。Editor/Profiles/导航 **10/10**、0 skipped（`90b5e62f-df4c-4606-bd20-75518bcdd6b8`），全 NSH **254/254**、0 skipped（`5c8ceea7-8c64-4c8d-a3f1-0f3cd559a3c3`），是本地软件挂载回归，不是 CI 或原生实窗。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test editor_draft_navigation --test flows --test navigation_preview
    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1

### 补验：在 Editor 没离开时 Core 换代

旧代码只加同一回放 `d7029816dba86b550734b79d31a59c5490cb74c8`。在 A 真实打字、Save 可操作；保持 Editor 不离开，读到 B 已选择同 ID、同 workspace 的明确回读后，旧程序仍呈现可操作的 Save（定向 0/1，`7e79dab6-099d-46cb-9f21-905786ff4e6b`）。没有点击旧 Save，不能把界面可按当作真实误写。

在生产修复无改动的测试提交 `5605e86799614f97e2036a72352c6624df272175`，同一 mounted Editor 对 B 不再给旧草稿可操作的 Save，继续送普通字符不能写进旧草稿；fake owner 账本只有 A 的原 Load，没有 Save、脚本或任何外部动作。该例与重开/放弃的原例 **2/2**（`f1cff6c1-73b0-4312-8ab6-665844b94fbf`），软件挂载合成验证，不代替真实写入或其他平台。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test editor_draft_navigation

## 续轮：NSH DNS 未观测时不把默认值当作可写设置

同真实 Settings → DNS 入口、按已量的模拟桌面根 1180×780，固定旧回放 `306f357ae8ef16d3226a63b18fa7fdcfd233b47c` 喂正常的 Empty/未报告合成观察。旧 Fake-IP 可见可按，合成 owner 确实接到 `ApplyDnsSettings{enhanced_mode: FakeIp, expected_profile: None}`（定向 0/1，`a1e79fd1-c47a-4f84-9974-9f4775a738fb`）。只由假 owner 记录并拒绝，不是系统设置被修改。

程序 `78cbda8d6274318237bb44fe48a6d42d9a9ab6cb` 只在观测 Ready 时展示和允许配置操作；非 Ready 明示缺失/失败而不展示默认关闭为事实，变更手势在作用域中重新校验，合法的 Ready 仍保留原可选 profile 语义。状态读失败退役已渲染写入口，用户 Retry 只重读后可恢复；独立 Query/Hosts 等诊断入口保持，不声称所有 DNS 来源/授权、曾禁用平台或缓存动作都已认证。固定 `fca7072e7749a703d06a93184a2856fd6412fc7c` 与此程序仅无关 Editor 测试/证明文档不同，实际设置/控制 **7/7**（`5d8d4263-479a-44b6-b374-6526e3d7cc8e`）、NSH 库内 **144/144**（`9f7cd864-1100-43a9-a840-c2b302ad2b74`），均 0 skipped。无真实配置、查询、缓存操作或流量。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test dns_settings_observation --test pilot_controls
    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --lib

## 续轮：NSH 连接详情不跟着可复用的裸 ID

旧 `fcd58b83ad1e6e4c492a990a888a2275c1dfa637` 是只加真实合成连接页回放，Test `4e9a82fe-9e45-444f-a4e2-2da7cb8e6108` 1/5（其余 7 未选）。原行真实重排、一次 Failed 后恢复仍保留详情的对照通过；Ready 移除、Empty 移除、同 ID 的新 start、新 Core 激活同 ID/start 四条在已看见替代标题时都误展开了新行详情，不是点击未送或示意图。

修复 `c9875093634b3ae0aed8d1e61c3b13f5a0540f94` 用观察到的 Core 激活、原 ID 和 start 持有详情；用原始权威列表退役，而不是依赖筛选后的可见行；Failed 不当作移除，暂停仍保留已冻结画面。只读详情不借用断开权限；实际按开/搜不到/清筛选仍能恢复原详情，不触发关闭。固定实测 `78cb85039f8991267db1a76fe01fbcbc8e8c50fe`（仅证明文档与程序版本不同），原有暂停/断开和新增 6 个详情场景、NSH 库内合计 **157/157**，0 skipped（`ae608641-8e82-4000-acb6-1f681a6e5861`）。新详情路径合成 owner 零命令，未访问实际连接、流量、账号或 VPN，也不代替 Slint 详情与其他平台实测。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test pilot_connections --lib

### DNS 与连接详情合并后的全 NSH 回归

固定测试提交 `78cb85039f8991267db1a76fe01fbcbc8e8c50fe`（树 `23d66b7c8ca730375fa53cf561ec407be26a8eea`）
与 `224bd91bdfa746395b959f32d2f87883fbcbf5b5` 只差此证明文档；同树组合了 Editor、DNS 未观测闸、连接详情身份和既有工作。
全 NSH 本地离线 Nextest **263/263**、0 skipped（`ff0b8e52-fc62-45a2-9599-595c99c76ec3`）。
这是 Linux 软件挂载和合成 owner 的回归，不增加 CI、真实内核或平台实测范围。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
## 续轮：NSH 高亮连接标题上实际显示的端点

固定旧回放 `30a40e0b0b177dfd64b8375a7ed6f7123ff67b99`（树 `21b0e51a033102c01ffab55d163cc00d8661acdb`）只加合成回归。真实挂载连接页输入混合大小写与首尾空格的端点片段，观察到只剩目标行 1/3；原标题却没有着色的 UTF-16 跨度：实际 `[]`，期望 `6..27` 的原文 `est.fixture.test:8443`。旧运行 2/3（`2bf9d5bf-acaa-4fce-b7c3-ab708c94bc92`）；原完整端点和隐藏元数据匹配未额外显示的对照仍过。

程序 `8fab8163ff47352f9ed5cf8860db35c56b35ebb2` 直接消费本次共享过滤模型缓存的端点片段；仅当整段与已绘制的端点前缀逐字一致时标原文本，同一段落、可访问名称和原标题不变。现有进程文字不加标，隐藏的匹配字段不增加到标题。暂停时原行以及原来的匹配跨度一起冻结；恢复/清除由当前读回和搜索决定。

固定实测 `52f5723daa5417159ace67e728fa813cf4fcc694`（树 `e3c8b5c5ada01f540bdc101859ce420be5ec6ce4`，与该程序同树），新旧连接回放和 NSH 库内 **160/160**、0 skipped（`e9d76a90-b3b4-4bdf-81d7-a21c5b2ebeb6`）。实际 mounted 软件文本检查原片段（Unicode 前缀不移动）、对比度至少 4.5:1、可访问名称、隐藏规则只参与匹配、暂停到新读回后再恢复、清除和无匹配；合成 owner 观察零命令。不是 GTK 原生像素、Slint 高亮、真实流量或其他平台实测。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test connections_endpoint_search --test pilot_connections --lib
## 续轮：一次读取失败不清掉同源的 NSH DNS 草稿

固定旧回放 `a873adbca5eaafd9ea4e7cce4bc640845abd193d`（树 `01359c185616d4987ae8e4f069a5d7a7dc7801bd`）以实际 Settings → DNS 控件输入合成保留地址 `198.51.100.53`，不按 Apply；在同 Core 和配置下发布 Failed，再点只读 Retry 读回相同的配置。旧实现留下的是已提交的 `192.0.2.53`，不是草稿，定向 **0/1**（`4b41bdd4-ac5e-45ac-9cc3-15a01d622aca`，另两条未选）。

修复 `4f47b2518e64e332c2ff5735a8cb41a77654f146` 保留同一页面进程内尚未提交的草稿，非 Ready 仍撤掉编辑和写按钮。失败前后都必须是同一完整 CoreScope 与有 Ready 证明的配置；若观察到更换会退役旧稿，换回旧身份也不会复活。仅恢复到已确认的同源，真正变化的已提交字段仍按原逐字段读回处理。用于写入的原 `expected_profile` 独立保留（含 Hosts Empty 仍带配置 ID），这不等于使用 Empty 证明能恢复草稿；合法 Ready 的原可选 profile 编辑边界不扩大。不落盘，不增加跨页或重启恢复。

固定实测 `c34e429e7848bae4f087a3258e435b844b978d94`（树 `b3b6cf11e768c567b78882fc212f17e39a8f7a37`，与程序同树），含同源恢复、换 session、换 profile、失败中 A→B→A、未证 profile、旧 Empty/Ready 和 Hosts Empty 写围栏。新草稿场景均零合成 owner 写入；已有合法 Ready 场景仍检验假 owner 指令。含已落地连接端点标记与详情的全 NSH **271/271**、0 skipped（`291cee2b-688f-4dd1-b6d3-1b78066faca0`）。这不是实际 DNS 请求/应用、真实内核、CI 或跨平台验收。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
## 续轮：NSH 导入失败不把订阅来源带到错误提示

适配器可能在连接异常的诊断文本里带请求地址。固定旧 `9d0a64edf9fd51dea6d6deb546ff9c523ffaf9be`（树 `8e96ee128a7a65905e578655bf062c9a87b737db`）只加合成回放，不建立网络客户端或发送请求：在真实导入对话框输入保留域名的虚构地址，假 owner 明确拒绝。旧界面在预期输入框之外的错误节点重复路径/查询，实际取消后 shell 提示仍含同一来源；编辑稿保留、只在手动再确认时重试的对照通过。旧定向 **1/3**（`6987b07c-87da-4b0a-80b5-296f10f5b764`，11 未选），不等于已发生过真实泄露。

程序 `2d6ce2ba1813a365a56a5e96d02b06e61e52f053` 只让导入拒绝投影为本地化类别及结构化 YAML 行列，错误诊断原文不放进提示；导入及其读回不会写入或抹掉其他操作的 shell 提示。保留按下时捕获的原可选 CoreScope、旧 owner 退役、合成成功读回、取消与用户明确重试；新测试没有改变实际订阅适配器/下载认证或读取真实剪贴板。

固定 `81d9722b96395c5fb1eb723254c9cf537ef4033e`（树 `3ea545f5250d783eb6dd78d757081c8581845058`，与程序同树）挂载导入三回放、可访问控件及 NSH 库内 **161/161**、0 skipped（`f2f92df0-ffad-4d9e-ae78-8962301b76ac`）。两失败路径的断言原样保留，也确认有无作用域的原边界和无关提示隔离。这里只验证 NSH 自身弹窗与 shell，不代替 Slint、核心日志、第三方站点或真实账号验证。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --lib --test pilot_data --test profile_import_accessibility

## 累计补验：Slint 同步恢复夹具与全包软件回归

固定 `aa6269318f33858190ca88784ac1700b5e947377`（树 `e4dffc56258783eae2fc822f961f0f87155772c0`）实际全包 **432/434**（`a7821c65-df8f-43cd-ba12-1775bfc550a4`，0 skipped）。两条旧恢复回放都收到真实的 `NotReady`：合成夹具虽有当前 CoreScope 与列表，内层 `history_status` 却未提供，合同缺省为 Loading；这是夹具不完整，不是绕开 `Failed`历史守卫的理由。

`c64630c8c0d608b031a206a4f94db0ed5f11f891` 只为已发布一条假记录、具明确 CoreScope 的 Sync 工作台夹具补 Ready。生产不改，原准备/取消及命令账本断言不改，Failed 带旧行仍不可操作。固定唯一测试差分 `863dc9d1a906be95b5b948b3d7666805d851a14e`（树 `91817c0e94774e02c9d65eacd0817f7abd300811`），与该提交间仅 NSH 代码与证明/清单不同，Slint、共同生产依赖和锁未变。同步与工作台定向 **14/14**（`a47bee49-324e-49d2-87c7-a586d47bac37`）；全 Slint 本地 Linux 软件 **434/434**、0 skipped（`ed2b8627-db60-40fe-b215-7625dbe25837`）。三次均为隔离合成检查，不进行真实恢复、WebDAV、CI 或其他平台验收。

    cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1 --test workbench_service_path_tests --test sync_navigation_tests
    cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1
## 续轮：NSH 控制器读回短暂失败后可以重试

旧 `f692497c8c35548707088822c85503831a08a05f`（树 `c07cfc8ed97fb03e6de1f39704ba4dc1e7f64858`）以实际 1180×780 软件挂载操作：首次 Apply 确实抵达合成 owner，带原 CoreScope 和 revision 27；Settings Failed 隐藏控件，回 Ready 后输入合规新数值，假拒绝回执接收者却已被卸载，Apply 仍禁用。旧定向 **0/1**（`68b42225-afdc-473d-a0c3-801bb25b4a06`）；没有实际绑定、流量或跨 Core 误写。

程序 `e70786b2f829c6742b867b23f0b2592e9dce743a` 在用户按下时捕获已核对的目标和命令，由 Settings 页持有异步请求，不由暂时退场的控件持有；无权威 Ready 不显示控制器写入口，待定无重复，收到此条 typed 拒绝后可以在重新观察到的 Settings 手动重试。可以显示成功的回执必须仍为当前 Core 且与 Ready 的 revision 和端口相符。新增合成对照先确认 A 的迟到回执及只读刷新实际发生，再检查 B 及同投影的后续 A 无旧成功提示；实际输入另一非提交草稿只观察入口解锁，账本无第二命令。

固定实测 `2423880f7373506f24afcfb8e0c265a35510001a`（树 `1ff75592056e1c1135c9004fcbdbd487aabef60d`，与程序同树），含原回放、迟到回执和既有设置导航 **8/8**、0 skipped（`2ce174ca-c231-46f6-ae71-f79f0876d342`）。只验证软件挂载合成端口，不扩大或认证既有 transport 未确认、真实控制端地址、其他平台和 VPN。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test controller_endpoint_recovery --test controller_endpoint_receipt --test pilot_workspace
## 续轮：NSH 连接端点匹配的 GTK 两宽像素复验

[原始回执](evidence/nsh-connections-native-080.json) SHA-256 `99144f3ed4ac53b595ea456810d18311a504c77c35e8823b5be32e4a98c15c1e`。当时用公开产品 `4fac707c7692eb41d0630c465bd4996992c25a9d` 加一个合成只读示例，固定本地 `017ec336ff3f0e5719a5e1572875a4f925ab09f9` / 树 `7bf4d8c3836e5f388c506fab85edb43e544c37fc`。默认桌面特性、离线锁定 ELF SHA-256 `aacadf64ccbbdadb2e787294eda5de666788de4a5469aa52912fb49e0d6da750`，BuildID `3625d2da1b4570640740ad9174b8101dff381ff4`，驱动 `0c22364d613b049331edcf8fab98867a3fb7f3db6b15deca64cfcfeb2cfd11de`，六个原有工具亦绑定在回执。早前同 ELF 的 OCR 没稳定读出一个错项，只是采集器不充分，不能拼入本回执或称产品红。

同一正式 GTK/XTEST 回放实际 **1180×780 7/7、720×480 7/7**：三个原行独立，录入后真只留一个，错主机/端口从正文消失；原端点的准确片段有蓝底黑墨（**6.306:1**），两侧未命中字形原像素不变，只命中隐藏规则时不外显/不画标，Clear 恢复三行和原色。合成 owner 读 59/46 次、写入 0/0。6.306:1 只指连接标题标记，不是搜索框的字，输入可读性另验；不验证真实流量、断开、系统输入法或 Slint/全平台等价。

`5acaafc151187e05cf910ea198d6743f597970ce` 收录同一工具/夹具与未改原始回执，配方已独立由公开基线重建同一个源码树并核驱动摘要，新增工具 Python **7/7**。复跑见 [步骤](../scripts/parity/README.md#nsh-连接搜索高亮原生-gtk-测试夹具)。重建的提交/ELF 可有不同摘要，不能冒充原二进制；只启动认证私有、仅回环及 seccomp 封锁的合成 GTK 例，锁定 Mihomo 只允许版本查询。
## 续轮：连接搜索输入可读，键盘回焦后能直接筛选

旧真实 GTK 诊断中，暗色输入占位约 **1.20:1**、实际键入 **1.353:1**；独立固定旧挂载 `4614e8747a8655751060e24e679de7abba90351c` 确实找到输入，但实际缺少明确配对底色，定向 0/1（`cb43936e-3368-412e-9e34-712c84a540a5`）。

`1d42d8fb23f0eee88a93871c41a1bd464d441c44` 给原输入加中英文可见且可访问标签、成对主题墨色与底色、键盘焦点边线；搜索语义、分组和暂停只读不变。固定软件实测 `ece43cd7c807e80a0f93d3f51cc4ffc24392c611`（树 `5d3e389d7d2db89b1f7e20e9efa3d52e1e9add27`）定向 **17/17**、0 skipped（`5a71e746-80fb-4236-aae5-dd0f5843b231`）。生产与测试字节等同于此切片，分开验证的软件深/浅主题与实际暂停不算浅色 GTK。

[原生暗色原回执](evidence/nsh-connections-search-paint-080.json) SHA-256 `e6ff404e98adc70d7407949004991843385ee8da95cb140462656a404f6c8595`；构建树 `6b18cfea734f2aa2087f7afe7de9742645fc44a6`、本地固定 `e813cee923583d432d6ad3b6b267386730155084`，仅比旧只读 GTK 示例源多上述三个样式/本地化文件。实际 ELF `fd35b3d4ec84d3a898b52d6c9e14d5a2898e16954ab5d3433e73098c97fc2af5`、BuildID `5856d26a81f9e9322e89a877b1a780d2ee53a59d`。同一次 1180×780 与 720×480 真 GTK/XTEST，独立标签、实际占位、键入墨及两道键盘焦点边线都有 **14.866:1**；Tab、Shift+Tab 后不再点击，真键入完整端点并筛至 **1/3**。每窗合成 owner 读 23 次、零写。不按断开、不接真连接或 Core、不称系统 IME/其他平台；第一次采集 OCR 漏读同帧提示不当作产品失败。两次真实场景各有自己的原回执，没有用之前的端点标题高亮图证明这次输入。

复跑见 [暗色实窗可读性](../scripts/parity/README.md#nsh-连接搜索输入暗色实窗可读性)。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --test connections_search_readability --test connections_endpoint_search --test pilot_connections
## 续轮：NSH 概览能区分自动重连与普通故障

旧固定回放 `5147a0e319c837d75736b26d5cbf9388ff762375`（树 `38ca2cde8f4728d8f0ca8bdedd2d0fcbf2b4b27e`），实际 Linux 1180×780 挂载已读到合成 Core 故障和保留但标为失效的 8 条连接；同一 owner 正发布 Waiting（第 2 次、3000 ms），概览却没有相应提示。旧定向 **0/1**（`db159493-c359-4638-b1cb-e6dc40844e82`）。NSH 的 Doctor 页和 Slint 的独立工作台另有投影，不把它们当作普通首页已覆盖。

`3a8f71aae2d5e761b30592708022a11b019ffbec` 只在桌面当前真实来源类型的同 Core 会话有相符的 watchdog 与重连观察时，显示现有共享等待/重启文案；不转显原始 mask 消息、不启动倒计时/控制、不把已经失效的指标升级为新鲜、不用旧 session 状态冒充新激活，也不替代 Android VPN owner。实际新回放观察到 Waiting → Restarting（没有 0ms 假倒数）→ Running，新会话的真实读回为 11 条合成连接，旧提示消失，原生命周期与流量写法保留。

固定 `60ea89b6cb9ec885f1a868eaea7d636330dd9d0a`（树 `df076313a4a3ce4b8a7f5a01bafaec6564d1110c`；概览程序与回放字节一致）原有控制与库内 **152/152**、0 skipped（`f25ca8a5-9f49-4f5d-8603-1573e5bab3f7`）；新概览路径 fake owner 零命令。只验证合成读回，没有启动内核、网路或真实 watchdog。不称覆盖所有平台、Demo 或不同 owner 状态组合。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --lib --test overview_watchdog --test pilot_controls
## 续轮：明确拒绝保存后，重开同一 NSH 文档仍有草稿

旧程序加合成挂载回放 `e9a796af58889e7c2eecc91bd9631a83def02f61`（`2e5b2c00-6b34-4586-8717-3b5398f57fbd`，**4/5**）：在真实 YAML 编辑控件按 Save，明确看到合成 owner 的 Permission 拒绝；保持同 owner、同源 Ready 回到列表再重开，旧程序只显示原文，丢掉了仍未提交的修改。无有效写回执及换 Core 两个负对照没有复活旧稿。每条 Save 只到假 owner，不写实际文件。

`36089d0d084341bab8fe97cc3b7df946f05581ff` 仅在当前、明确不可重试类别的 typed 拒绝且同一 host/CoreScope、完整 Ready workspace、原基线摘要都被新样本复核时，重新保留同一个进程内原草稿。没有新 Ready 不会把缓存读当证明；已更新走快路径，尚未更新时最多等待 1.5 秒看真实镜像发布，再做一次只读核验。该界面不会重发 Save、不恢复解锁，也不把模糊回执、旧 owner、失败读或未更新镜像当明确拒绝。既有导入隐私提示隔离保持。

补测试用明确手动时钟：固定 `53cd5bfe6f1585623f1c6c369d482950996cd57a`（`d5873819-f9bb-45be-be63-d9990b6649ca`，0/1）证实短等待候选在模拟 800 ms 的合法新样本之前已经错误完成；更早使用非手动时钟的夹具初始化报错不计产品红。与程序同树的固定 `ccdd97688adc8d77c700b61ae032036974db1547`（树 `bf22911076d56cecacfcf821b13e00d5dfaac4a6`）实际接受晚到的同源 Ready 文档，拒绝传输读失败、带旧内容的 Failed、陈旧或一直没更新的 Ready；新回放各只有原本一次假 Save，重开只 Load。

全 NSH 隔离软件 **287/287**、0 skipped（`83ed4037-eebd-49f5-aaec-f9c418e08822`）。包括截至本轮的连接可读性、控制器和概览改动，不是 GitHub CI、真实配置持久化、内核或真机验收。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
## 续轮：NSH 代理搜索可以查屏上组名

固定旧 `e0a7f29c466cc44ae7714293796bba94e2154ebf`（树 `21f0dfdb1720616a2039196194415c6b212b75be`），实际挂载 720×480 代理页读到 Amber Relay 及三条合成成员。普通节点查询、无匹配和键盘清除正常，直接输入原组名却把标题与三个成员全隐藏，并误报没有匹配的节点。定向 **0/1**（`d5d6ebfe-98b8-4c27-801b-77b4980b02b1`），没有调用测速、切换或代理。

`7e9b53b826916326b155cfbe61a65d7d2dd82d5c` 对已经有资格显示的组标题复用原有共享匹配谓词；命中组名时，原本能显示的成员不必再逐个命中同一组名。保留健康、隐藏、折叠、顺序和操作约束；延迟阈值不会当作组名匹配。共享 Slint 模型委托到同一原匹配实现，不在本项声称两个真实界面等价。

固定实测 `4d4f686da4e38a2fe31f13ba642d379129415115`（树 `335b5b946d15bf58a8c81f01ed273aa99ff094b7`，与程序同树），原挂载回放、布局/排序/作用域和库内 **150/150**、0 skipped（`26bf113c-daf7-4011-8a0d-0d233716073d`）。共享模型定向 **15/15**（`949725e2-519e-41ea-8996-f3f84f210a5f`，另 460 未选）。新挂载路径为合成 owner 零命令，不包含节点延迟实测或原生窗口。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --lib --test proxies_group_search --test proxies_grid --test proxies_order --test proxies_scope
    cargo nextest run --locked --offline -p infiltrator-presentation --no-default-features --lib -E 'test(proxies_page_model::tests)'

### Android 当前离线资源边界

2026-12-17 UTC，固定 `9b555562f4fbac353c7a095681a38acc9e7591ac`（树 `9c256f0c4aaf3571b264a1dab01027cc54ecbf0b`）只核当前隔离环境。没到 host JVM 测试门：本机仅有 JRE，缺编译器、锁定 Gradle 分发/依赖缓存和 API 37.2 SDK。重建 ARM64 debug 还缺对应 NDK/Build Tools、Android Rust 目标标准库/依赖和锁定 ARM64 Mihomo；项目路径中的 Linux amd64 资产不能替用。未下载、未构建、未签名或接设备。预置上述锁定资源后，再走 [原离线验收入口](../android/docs/NSH_ARM64_VALIDATION.md)，其中旧 APK 不是本提交产物，更不是实机 VPN 证明。这项不阻塞当前桌面开发。
## 续轮：NSH 日志导出审阅不跟随替代会话

旧程序 `403ceeee11ded185ad54cb6d0f6bd2d5b594e851`（树 `c371b8eb3b0da3224f6e73c701d795aef9ccc9a6`）的真实挂载合成回放：实际按导出取得 A 的脱敏审阅，追加同 A 日志仍是原先一条的快照；换到合成 B 后实际已显示 B 的日志、A 行已退出，A 的「保存快照」却还可操作。旧定向 **0/1**（`bdbae839-8076-4cb4-9362-afc938d72479`）。没有点击保存，也不据此声称既有后端会接受跨会话导出。

`7249a9812102f703ec5691918c94e3f779fdebe2` 把审阅绑定到按键时已确认的 CoreScope 和独立开窗身份；同源新增日志不重写已审阅快照，来源退役/未确认时立即撤旧确认与重试，而且不会自动替换送 Save 或 Cancel。旧 Prepare 等待中的回执，即使与新 review 重复同一操作号也不能进入 B；实际合成晚回执已送达，B 在自己的回执前保持等待，随后只显示自己的两条审阅，两次都是 Prepare，无保存与取消。底层 writer 和原授权不改。

固定实测 `13a63f288f92112ea127ed77e99015cc78d0958b`（树 `6aa1c2c9850609d7c99ee3abc1df2f5c1ae6aabe`，与程序同树），原审阅回放、延迟交错及既有 Logs/库内 **156/156**、0 skipped（`c5c1d662-61d9-4cc5-8f54-d6efca22a4c7`），本地软件挂载、纯合成 owner。不读取真实日志、不落文件、不验证系统文件选择器或其他平台。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --lib --test log_export_scope --test log_export_pending_scope --test logs_workbench --test pilot_logs

### 代理组搜索合入后的双侧补验

固定已推树 `736737e5b61dc8766a18ceb94dc3f9f7fa4aea63`（树 `fd37322b32a57b5e58dcee4e9311ec2f06211e84`），日志审阅修复前的全 NSH **288/288**、0 skipped（`2fae58fd-4d21-4de2-b753-965b7a4a0904`）。独立 Slint 在实际同源代码 `4d4f686da4e38a2fe31f13ba642d379129415115` 对现有搜索生产回调合成回放 **16/16**、0 skipped（`6931b71b-b9af-421f-bdaa-86fdbb362b90`）；不是 Slint 原生实窗、新 NSH 组名专场、真实节点或 CI。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
    cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1 --test page_search_business_tests

## 续轮：NSH 快照恢复确认只信当前会话和已核实历史

旧固定 `51aac0c6f1dae8440bec0ecae77e3efd92406a07`（树 `a918bbc7e98d4ad48400344217367cab785224dd`）只加真挂载合成见证。Editor 同源审阅带到 Sync 的正对照通过；Sync 已读到替代会话，或同一会话的历史明确 Failed 时，旧预览还在、旧「恢复配置」仍可按。旧定向 **1/3**（`136d58fd-fd9c-4334-b81e-aca5cefcfa5c`）。未按恢复，没据此声称后端曾提交跨会话恢复。

`4149157fbda05d2c1cd2a0d8c26103c7acc9a498` 把恢复审阅绑定到具体打开、宿主和 CoreScope；来源必须仍有对应的 Ready 历史，当前页也必须有可用读回。换代或历史不可信时，撤掉旧预览、确认和恢复重试；同源合法审阅可以从 Editor 到 Sync，Sync 的活跃配置列表不必复制 Editor 的非活跃项。A 已获准的准备回执晚到 B 时只可能留下供手动取消的旧审阅身份，不显示旧内容。只有用户明确按 Cancel 才向仍是同一宿主的命令所有者释放对应令牌，等匹配的 typed 回执才关闭；没有自动恢复或取消。整套运行时重组导致后端审阅所有者更换并拒绝旧令牌的情况不算本次已覆盖。

同源树的固定 `3b3f1dfc7de9ff338da78512a61f2ab7c82b94e4`（树 `b1bb9fbaf9b86100ad0bd509d00521eb6601b8cf`）的 Edit/Sync、真实控件合成挂载 **26/26**，0 skipped（`4f4b2a07-b1fa-4686-a0bd-a9b89adbb6b6`）。其中 6 条是恢复审阅路径，已观察 Failed 后同源手动 Cancel 及新审阅、换代后实际释放 A 的迟到回执及 B 的新审阅。不按恢复、不接 WebDAV、不写真实配置，不能代表设备或写入验收。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --test snapshot_restore_review_navigation --test pilot_sync --test sync_backup_observation --test editor_draft_navigation

### 现有 Linux 支撑：全 NSH 软件与默认 GTK 目标

日志审阅已入库、此轮快照修改之前的固定 `d69a796171045a8a76e6034a079f11ca25b56756`（树 `826a17f30b64d1222ee098e7566e404c9ae7cebe`）全 NSH 离线软件 **290/290**，0 skipped（`ae797d63-e4d8-418d-bdbf-edbced429e38`）。

在已入库代理组搜索程序 `7e9b53b826916326b155cfbe61a65d7d2dd82d5c` 的同一源码树 `335b5b946d15bf58a8c81f01ed273aa99ff094b7`（本地固定构建源 `4d4f686da4e38a2fe31f13ba642d379129415115`），默认桌面 feature 的 Linux x86-64 debug 二进制在隔离环境编译退出 0。ELF64 PIE 链接 `libgtk-4.so.1`，213871624 字节，SHA-256 `97e4b8b2661be942457692db53ab4c732b8f1e4badf52f9c42686fb9b3c8b3b7`，Build ID `5451b128aea7886044c5700f9fe1561ab6bddfc7`，构建日志 SHA-256 `202272490614270807cec402d9ccac0b69711bb06655ed8983f977adcc749d16`。只编译和查 ELF，未启动实际 NSH/内核，不是后续提交的二进制、兼容发行包、真机或 GitHub CI。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1
    cargo build --locked --offline -p infiltrator-nsh --bin infiltrator-nsh --jobs 1

## 续轮：NSH 系统代理不把不可用状态当成已关闭

固定旧 `410bb43376966ad0d79a085dbb483e817b596a9b`（树 `e3a7e0f1f56971d41377c62339fb914517384388`）用真实 720×480 Settings 软件挂载、合成 owner。确认开启、关闭的两个正对照仍走旧按钮和相反意图；Settings 外层继续 Ready 时，专用观察变 Failed 或 Unsupported，旧界面都误报关闭。两个按钮仍可按，分别多提交一条假 `SetSystemProxy { enabled: true }`，未显示原因。定向 **0/1**（`4b1846ec-4705-4e54-8506-b045427b70da`），与真实 OS 系统代理没有交互。

`705576eaa289d6ffe651a98655cb5367db1c6fe7` 只让该行使用共享的系统代理专用观察与文案。明确开启或关闭才保持可操作，继续走原作用域与 owner 读回；未知、失败、不支持不再回退到一个能按的假关闭。失败和不支持分开展示，适用的失败原因脱敏、限长。没有改通用设置刷新、代理端口或其余开关。

固定 `d17e46bf0349ad853fcc49bdff53afac7a8df6c0`（树 `26fe5c986513647be0038e5092dbfa8ad7fa457b`，与程序同树），库内现有控制及挂载回放 **152/152**、0 skipped（`e8f7eca6-684c-4b08-b770-ee5870d25b25`）。合成 owner 只收已确认开关的两次请求。Failed、Unsupported 实挂无额外请求；没有切换真实 OS 设置、实际代理、VPN 或检查其他平台。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --lib --test settings_system_proxy_readback --test pilot_controls

## 续轮：重组后的 owner 能确认旧快照审阅已不存在

旧实际应用测试 `5655a49b88cfab0b86e7fa394eb365b9b184414e`，从两个独立内存 SnapshotApplication 执行。B 重组后确实没有 A 的审阅，显式 Cancel 却返回和 Busy 同一大类的 InvalidState，旧定向 **0/1**（`617e39aa-3c24-4746-9fca-de44a100680d`，其余 726 未选）。固定旧软件挂载 `789e58d3be0c3f565c2bcce8226c38d4f156e6dd` 也真实读到 B Ready，但这条拒绝使旧审阅持续挡住新入口；Busy 仍应保留审阅的对照通过，旧定向 **1/2**（`51ed8a2c-19a6-4693-bbf2-fa803fb206bc`，另 6 未选）。未按真实恢复。

`1e8fe33a6d6dc70da92b52adb60fa91c8463a21f` 只令显式取消区分同一不透明 ID 已释放、当前 owner 确实没有此 ID、以及仍在准备或提交而不能确认。确认缺失不会碰另一条审阅或写存储，Busy 与错误身份回执不会关闭旧审阅；仍不自动取消或恢复。原仅携带身份的成功释放格式可继续读取，常规释放的线格式保持原样。现有共享界面只接受匹配命令身份的 typed 取消回执，不猜原因字符串。

固定 `1ba96339d34a0fad26175aa475ed1742d8f8d345`（树 `9995214a2ab7797b653e438a41bd3bca08e49d5f`，与程序同树）：
- NSH 真控件合成挂载及原 Sync 路径 **20/20**、0 skipped（`32f983c5-113e-4860-bd86-e8cad9f99076`）。新四条覆盖新 owner 确认缺失后重开、Busy、错误 echo、以及 B 自己另有审阅不被触碰。
- 共享应用恢复定向 **5/5**（`b64f68cf-d0b8-4b5b-b8f5-808334102c93`，另 722 未选），共享回执/投影定向 **4/4**（`37fd8748-4428-433b-935e-bc4194891af5`，另 472 未选）。共享层兼容不是新的 Slint 原生窗口验证。无真实配置、外部 WebDAV、系统代理或设备操作。

前一个系统代理批精确 `f0906172ca690453102d4963bc9e9d7983acf26a` 的全 NSH 另为 **297/297**、0 skipped（`324f1069-0434-4ab7-93e0-14cc189f608e`），不把这项覆盖冒充本轮全套、CI 或真机结果。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --test snapshot_restore_review_navigation --test pilot_sync --test sync_backup_observation
    cargo nextest run --locked --offline -p infiltrator-application --no-default-features --build-jobs 1 --lib -E 'test(/snapshot_application::snapshot_application_test::restoration::/)'
    cargo nextest run --locked --offline -p infiltrator-presentation --no-default-features --build-jobs 1 --lib -E 'test(/snapshot_restore_workbench/)'

## 续轮：Linux NSH 代理选中读回不会把下一次 Tab 带离列表

固定旧 `da4a41fede1c867db33244bfbffe1f3287ee695a`（树 `d59787d4d1f56c6fbc6c14d5a147f0f0ab38e5e2`），在软件挂载的 720×480 Proxies 实际查询 Birch，用 Tab/Enter 触发唯一一次合成选择；同一成员的 owner 读回从 revision 7 到 8 后，选择控件在回放中重新挂载（节点 419→489），再 Tab/Enter 竟回到 Overview，无法打开详情。换 Core 或成员移除后按键没有误选的正对照通过。定向 **1/2**（`e0f60722-1375-4b61-b348-ca2f9f230bec`）；没有真实选择、节点或测速。

`c2003951ffd7d77b72207023f98c60595da0532b` 的 Linux 路径保留同一 Core、同一成员的选择控件，让自然 Tab 继续走已有详情入口，不强抢焦点。按下时封存渲染时的库存版本，释放还须符合原宿主、CoreScope 和 revision；中途变动或行退出不能借新读回重发。其他后台保留原不可变选择回调，Windows/macOS/移动端键盘未在本项验收；详情本身退出时的回焦和其它操作控件不在此项。

固定 `8088d08f70f98723e8c477f7fc7de5d0534b9740`（树 `6e04dc987cdf0bc93ce92d245ca96f1fc1d0a075`，与程序同树）**158/158**、0 skipped（`33cf7591-e777-4ea1-a190-cb0b4acbb29a`）：同成员读回后的自然按键实际打开详情，两处作用域/移除保护仍通过；另对按住期间库存变动与回归用生产手势锁做离线单元回归。未把该单元回归说成真实原生中途释放；本项不是 GTK 原生取证、实网络或 GitHub CI。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --lib --test proxies_keyboard_readback --test proxies_scope --test proxies_grid --test proxies_order --test proxies_group_search --test proxies_layout_intent

## 续轮：NSH Editor 历史跟正在编辑的配置，而不是正在运行的配置

旧固定 `004c1e97d59578b94518088ab22d76851cc6d212`（树 `ecfb0af01a9604ce7a543707a779e2bf2b61f2f2`）的生产命令和桌面读回组合实测：活跃配置 A 保持不变，Editor 选择且完整核验 B，正式作用域的 B 历史读取已经取得回执并入同一 owner 缓存；最终界面读回却仍提供 A 的历史，无法正确供 Editor 使用。Sync 的 A 历史是应保留的对照。旧 **0/1**（`93ffb231-be2f-4da3-9470-630a2cbcb794`），合成内存端口，不直接拼一个假的界面结果。

`8b1217cee771f498f501f71bdb7f886a37e3920a` 给 Editor 单独投影共享应用已加载的历史，仅当前配置和完整工作区已经核实才读取对应缓存；没有读取过、同 ID 的当前版本核验不再匹配或缺失时，不用活跃 A 冒充。NSH Editor 与其既有恢复审阅仅消费此字段；Profiles 的活跃配置历史、Sync 和 Slint 的原活跃配置目标仍保留原路径，既有确权没有放宽。仍不是 B 同一 ID 的旧预览如何在之后再核验时退役的完整验收。

固定 `4350b9b123d7cdb8ea1ac476474f27a3ad5a4227`（树 `12c156da3e9e96c2df7bba195860779a01b01886`，与程序同树），生产组合 **1/1**（`c29af4ae-d82c-4143-bff5-34209932a294`）、NSH 正常挂载与库内 **173/173**（`6b43c0c6-abe5-4b39-8ea9-06a73b7ed9e2`），均 0 skipped；共享兼容定向 **1/1**（`d0318776-5114-4c04-8c1d-5611bdea63c1`，另 664 未选）。合成实际验证 B 未读为空、读后独立 B/活跃 A、同 ID 不再核实时撤下，以及再切回 A；旧数据格式不提供新字段时可继续读取。未启动真实 Core、未读取真实历史、未联网、未恢复实际配置。不是 Slint 新实窗、设备或 CI 通过。

    cargo nextest run --locked --offline -p infiltrator-composition --no-default-features --build-jobs 1 --test editor_snapshot_history_readback
    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --lib --test flows --test editor_draft_navigation --test snapshot_restore_review_navigation
    cargo nextest run --locked --offline -p infiltrator-contract --no-default-features --build-jobs 1 --lib -E 'test(/older_editor_snapshots_do_not_supply_a_history/)'

## 续轮：重新加载同一配置不会复活旧的恢复审阅

固定旧 `45f71fc151c1610413a083f4e61702d16983d5e3`（树 `8293a41fe902478857cf85c7f3878aeafe8acf82`）的实际合成软件挂载：从已核实的 B1 打开恢复审阅，工作区变为 B2 未核实期间旧预览正确隐藏；使用真实 Editor 选择控件重新读取并核实同 Core、同 ID 的 B2 后，旧 B1 的预览和「恢复配置」却在 Editor 和活跃配置仍为 A 的 Sync 都再次出现。旧 Editor 项失败（`30ae5410-e723-43f7-8907-7a279f01961b`；该批另选了两条独立详情回放）。旧测试只核控件可按性并明确假取消，从未点击恢复；后端仍有完整工作区的拒绝门，不能据此声称误写实际文件。

`b9e0e781640dab87ce0d89763c6daad986f179ff` 把 Editor 发起的已准备审阅另外绑定到完整已核实的工作区（含来源、修订和选项）。未核实时保持现有不可确认提示；明确不匹配时移除旧预览、恢复确认和重试，显示取消后重新审阅，保留显式 Cancel。切到 Sync 继续核对来源 Editor 的 B，不拿 Sync 活跃的 A 作替代。保留原 CoreScope、宿主和同源跨页语义。

固定 `40f3d0ca89c8e019b6049c1a9f4b6b6376fc036a`（树 `966dcef1401f4c65cb6f00eddaa9bfec6dd9fc6b`，与程序同树），库内及真实合成挂载 **178/178**、0 skipped（`a1985d11-547d-4e20-b010-b9efaec7bae6`）；原 B1→B2 通过，正常同工作区跨页、合法取消和原有失败读回也继续通过。未运行真实恢复、访问外部 WebDAV 或写实际配置；本项不是其它平台、真机或 GitHub CI。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --lib --test snapshot_restore_review_navigation --test pilot_sync --test editor_draft_navigation --test sync_backup_observation

## 续轮：Linux NSH 代理详情可连续按 Enter 展开和收起

固定旧 `45f71fc151c1610413a083f4e61702d16983d5e3`（树 `8293a41fe902478857cf85c7f3878aeafe8acf82`）的 720×480 实际软件控件回放：Tab 到详情、第一次 Enter 已打开 Protocol 正文；详情按钮重新挂载（节点 431→489），没有刻意重聚焦的第二次 Enter 无法收起。旧定向结果见 `30ae5410-e723-43f7-8907-7a279f01961b`；在该批的两条详情回放中，连续 Enter 失败，换 Core/移除行不误触对照通过。零代理命令。

`971613cdde10022353d88dc749608cbaa135f88b` 的 Linux 路径在同一成员及作用域保留已有详情按钮，使实际展开和收起反馈更新而不换键盘停靠点。不主动改焦点，不派发代理或测速；仍以按下和释放时匹配的宿主、CoreScope 及库存版本限定旧事件。原选择、收藏和测速路径不变，其他后台的键盘不计入此项。

固定 `c205bb3cfaf940f5e90d75f0f270152e767d894a`（树 `934b0d2d6714db1e76dd3083a39da7499490ad2c`，与程序同树），原真回放、作用域及布局回归 **160/160**、0 skipped（`e57b210f-19ac-4932-90ba-5dd6f97952de`）。已看到不再重定位时能展开并直接收起，替换 owner/行不继承旧焦点，详情回放零代理命令。只是 Linux 合成数据软件挂载，不是 GTK 原生窗口、真实节点、其它平台或 GitHub CI。

    cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --lib --test proxies_keyboard_readback --test proxies_scope --test proxies_grid --test proxies_order --test proxies_group_search --test proxies_layout_intent

### Slint Add URL: typed errors stay in the initiating sheet

An isolated Linux software AppWindow opened the actual Add URL sheet with the pointer, then drove its registered Add and Back callbacks and the production worker against a synthetic owner. The fixture seeds fields and calls the registered sheet callbacks, rather than simulating physical text entry or popup button presses. On old source `0b074c46a0ae47c1bdc1cc3dc14e0b81e708974d` (tree `804ad99ae25c4327045e384a291115ebc821faa4`), exact same replay had **0/1 pass** (run `66c01d5f-6793-43aa-9c37-79d33640e55e`): the live error displayed the synthetic URL marker rather than the typed YAML location; after Back, a delayed refusal also surfaced the marker in the unrelated global notice. No real URL, token, account, or external request participated.

Add URL now uses its own typed worker reply, scoped to the current opening of that sheet. The applicable refusal shows only a fixed localized category or validated typed YAML location (the fixture asserts line 23, column 9), never the raw diagnostics. Back clears the notice and an old reply cannot write into the global banner or a reopened sheet. Existing local Age format guidance and unrelated theme errors remain available. File/QR import and global error policy are unchanged; dismissing is not a promise to abort an already dispatched background request.

Exact verification: `220c9a0803d19a8e2d26fa752b00e4445c497d5c` (tree `135c7ee2c39494fed2a227d059664f3ecea725db`; this change's program commit has the same tree), Linux offline **45/45**, 0 skipped, nextest `2fb722ec-a34f-4e29-9249-d8c8f8912539`. Rerun from that tree in an isolated no-egress Linux session:

```sh
cargo nextest run --locked --offline -p infiltrator-slint --no-default-features --build-jobs 1 \
  --config 'profile.test.package.infiltrator-slint.codegen-units=512' \
  --test add_url_import_notice --test age_credential_tests \
  --test profile_scenario_tests --test rules_and_settings_tests \
  --test subscription_settings_sheet
```

Additional whole-crate offline receipts, each at its own named prior SHA:

- **NSH 307/307**, zero skipped, `0c112464-7d84-4bc1-9240-637159ce8d6a`, `c205bb3cfaf940f5e90d75f0f270152e767d894a` / `934b0d2d6714db1e76dd3083a39da7499490ad2c` (the same program tree as published `971613cdde10022353d88dc749608cbaa135f88b`). Re-run `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1` in the same private Linux conditions.
- **Shared application 733/733**, zero skipped, `6cb0466b-91c5-45b1-9632-b60f2d427a44`, `b27b591375742b809bd426a9455aa88dd97112b1` / `10749728e36ed0e73e313662a64ab0a42856c148`. Re-run `cargo nextest run --locked --offline -p infiltrator-application --no-default-features --build-jobs 1`. This precedes the Slint-only patch.

These are local Linux and synthetic-owner results, not a new native-input screenshot, independent CI run, live-data check, release, or other-platform acceptance.

### NSH proxy Favorite keeps its Linux keyboard target through owner reordering

At 720×480, a mounted software replay focused Birch's Favorite. Its first Enter issued exactly a typed `Pinned` at preference revision 11, the fixture held the reply long enough to prove no speculative reorder, and the owner then published Birch ahead of Alder. On `22d07a5884a688bfd9f79e1d534a07afcaf77966` (tree `25b83129b804f223f671d4730eecf0c59c9539d5`), the Favorite pressable was replaced (445 → 505) and the second Enter without pointer or Tab did not issue `Unpinned`. That exact unchanged mounted fixture was **1/2**, nextest `eb22577a-1474-4518-893a-b8380fa3ee6a`; the same-ID replacement and filter-removal negative replay already passed.

Linux now keeps Favorite on the same keyed member without grabbing focus. A held press uses the inventory fence, observed preference revision and actual pinned value from press-down. A changed rendered membership, scope, inventory, preference revision, or pinned bit defeats the old gesture; release does not substitute a new revision or toggle a different value. The mounted fixture now observes the second Enter issue one `Unpinned` at revision 12. The release-specific stale revision/value/member scenarios are logic tests, not a native held-key experiment. Select, Details, Probe, and the non-Linux control behavior are unchanged.

Exact source `e6345e28739773ecb7d9da2f0293e3dfe7c790df` (tree `46a44082d192056053845eaf2e7f8d608936434f`; the published program commit has the same tree), **163/163**, 0 skipped, nextest `5dd54ed4-f429-4118-b10f-69439bf50d81`:

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --lib --test proxies_favorite_keyboard \
  --test proxies_keyboard_readback --test proxies_scope --test proxies_grid \
  --test proxies_order --test proxies_group_search --test proxies_layout_intent
```

Use an isolated Linux session with a fresh home and XDG roots and no non-loopback route. The software fixture accepts only its in-memory preference command; no selection or probe action, live traffic, actual Core, real preference data, native GTK replay, independent CI, or other-platform behavior is attested by this test.

### NSH subscription Filter: a catalog draft belongs to its opening Core

The actual mounted Profiles card opened Filter, typed `cedar`, then observed a replacement Core with the same profile ID and the same verified workspace bytes. Old source `f109eeb9c7c6ef720c6f110e7a4922a88c3e66c8` (tree `53e272678b74bca5115eedaaa03307b34a218540`) still allowed Apply, and the synthetic replacement owner's ledger received one `SaveSubscriptionFilter` carrying the old draft (generation 24, session 12). The unchanged old replay was **1/2** (nextest `d4f60e11-b3b9-4983-b8eb-f8590d77e639`); explicitly opening the replacement's form, applying its own `willow` draft once, and receiving its typed readback already worked.

The inline catalog opening now knows its weak host, Core scope and opening ticket. It retires on host/scope changes; an Apply gesture rechecks the same scoped Ready profile and produces its locally scoped dispatch before yielding. The existing verified-workspace comparison still applies. Drafts are not carried to the replacement or automatically written/retried. The same fixture now observes zero misrouted requests and preserves the explicit new-opening positive control. A result already admitted by its original owner is not cancelled retroactively; the code checks that the opening is still current before projecting its completion. No shared command contract, Editor filter entry or Slint behavior was changed by this patch.

Exact source `39c4e192515b2cbe8f2cb71fb272d3e67efe8672` (tree `1fd5a1331eccbfbacdd3c59324efbe9be4836f27`; published program has identical tree), **183/183**, 0 skipped, nextest `d6e51686-e6a8-4cf8-9a93-da54f8c18aa4`:

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --lib --test profile_subscription_filter_owner --test profiles_catalog \
  --test profile_subscription_settings --test profile_subscription_refresh \
  --test editor_draft_navigation
```

This is an isolated Linux software mount with in-memory profiles and owners, no real subscription source, file writes, VPN, other host, native GTK gesture or CI result.

### Shared manual Sync reports incomplete work instead of success

The two desktop surfaces use the same scoped `SyncNow` dispatcher. The underlying owner may return a report with per-item failures, even though the operation itself returned a report normally. Old source `21689db5e0606d7c089fe60752ac92abcb7f077c` (tree `0c7ce7a70319eb746ba2f157c931695998693ceb`) discarded those counts and returned `Completed` for both one success plus one failure and no successes plus two failures. Both isolated fixtures confirmed one actual fake-port attempt before failing the terminal assertion: **0/2**, nextest `67fafc0a-f2de-4c62-a96d-1f6c6f7a7930`.

The shared command now reports a typed incomplete and manually retryable result when its owner's report contains any failed action. It includes only the three safe counts, not per-item provider diagnostics. A successful or empty owner report still completes normally; an original provider error remains unchanged. No operation is automatically retried, successful actions are not rolled back, and the underlying report available to other callers is unchanged. The scoped tests confirm both incomplete outcomes and a separately requested successful retry, and check the terminal and event for absence of synthetic credential markers.

Exact source `89697bd935c3ccd1bd2b8d84e9a97b0749955cb9` (tree `019694b99263ac12ce51491d7b94b3e3e44c1286`, matching the published program), full isolated application suite **737/737**, 0 skipped, nextest `730df483-61fd-45aa-a52e-7701c3bc6e76`. Both zero-work and original provider-error controls passed.

```sh
cargo nextest run --locked --offline -p infiltrator-application --no-default-features --build-jobs 1
```

### Additional NSH inline Filter late-receipt replay

On a separate fixed snapshot `bbb9f25d44f393a22edb23dc62caa9ede6ff33e4` (tree `dd135be402326a6a0216ba1e189c3fdd58a8368f`), the actual mounted Apply sent one command to the original fake owner. After the replacement's heading was visibly read back, the fixture released the valid original owner's typed receipt. It did not display the former opening's success/pending state in the replacement, send another request, or modify the replacement's workspace. This adds a regression to the preceding Filter patch, not another product change. The two original mounted controls and the delayed receipt replay passed **3/3**, 0 skipped, nextest `a26ecf07-1102-4b35-8bf1-4e0d07511fc4`.

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --test profile_subscription_filter_owner
```

Both receipts used Linux software and synthetic owners only. No WebDAV session, real credential, real workspace write, target platform, desktop input, or CI was involved.

### Slint Add URL completion belongs to the submitted draft

A mounted Linux software replay began the first synthetic import through the production callback and worker, then used Back and opened a new Add URL sheet. After the first owner command returned success and its profile appeared in the real rendered catalog, old source `a5412f44cb061441cca122e29ddaaf245196e3bd` (tree `15c236ea74fd7bc919bab098d8cad89506160ad8`) closed the new sheet and cleared both unsent fields. The old result was **1/2**, run `ce88b219-d446-4daf-b66c-44350275fd39`; the preceding safe-rejection scenario still passed. The modal was opened with actual pointer dispatch to the software AppWindow; test inputs were seeded and the registered Back/Add callbacks invoked, not entered by physical keyboard.

The sheet no longer treats an increase in catalog size as success. It closes only after the current submitted ticket receives success and a Ready catalog from the same Core scope shows that submission's exact normalized profile identity. The unchanged first leg now keeps the new unsent draft after the earlier success. The positive leg checks that even its own successful command does not close the draft until its own row is published. Returning from the sheet does not cancel a command already admitted by its previous owner, and file/QR close behavior is unchanged. The existing sheet-local redacted failure path remains covered.

Exact successful source `054b004dd43f75f6f66f5113626ed93a7d5e45ad` (tree `a8c5bcffd8bc8fa934f5161fb2b2705633e6ce10`), **46/46**, 0 skipped, nextest `3a590bcc-4279-4e71-aad0-89b569c5615e`. Before publishing, GNU x86_64 offline Cargo graph comparison against the actual staged source `8c91d3c59f85cbe42a7873431d137e1e0bda481b` (tree `36f627acdae4069f4d1ec2773cc0a8097caf801f`, program tree) found an identical selected graph (1,347 entries, 9 local crate directories with byte-identical files, unchanged root Cargo manifests and lock; normalized graph SHA-256 `794abd9770e382a0828737f39b4d6c1ce69e1c0dc56bf1b2bdca750166b8eca4`). The unrelated application, NSH-test and Android-script commits do not enter this no-default-features replay. An additional rebase build at `c06f8581f6d169a10275ef2e0d9d320bd5a35e35` was killed by SIGKILL during compilation; it did not run tests and is not counted.

```sh
cargo nextest run --locked --offline -p infiltrator-slint --no-default-features \
  --build-jobs 1 --config 'profile.test.package.infiltrator-slint.codegen-units=512' \
  --test add_url_import_notice --test age_credential_tests \
  --test profile_scenario_tests --test rules_and_settings_tests \
  --test subscription_settings_sheet
```

Only synthetic owners and inert URL values in the isolated Linux software session were used. This is not an actual subscription fetch, native input evidence, default desktop host build, device or CI result.

### NSH Profiles returns keyboard focus to the row that opened YAML

A mounted Linux replay filtered two synthetic Profiles cards down to Cedar, opened its actual Edit button, and read its Ready YAML through the owner. On old `d89110531a9a6a14c79add3442cb9d880de47807` (tree `3be1df4b259a320875381e046502a6badfb4ff13`), Alt+Left correctly retained the search but requested focus on the workspace container (15), not Cedar's Edit (443). Pressing Enter without a pointer action or another Tab did not reopen Cedar; the owner saw only the original scoped document load. The selected case was **0/1**, nextest `6caadc87-7c40-44c6-9c63-82a474aa840f` (ten other cases were not selected).

The Profiles row's actual Edit now supplies its element reference to the existing navigation mechanism after the document load succeeds and the surface is still there. Returning restores the filtered row's Edit focus if it still exists, with the existing fallback for a missing opener. The same replay confirms direct Enter reopens Cedar and the synthetic owner receives exactly two same-scope document reads and no writes or selections. Search state and the other navigation paths are not changed.

Exact source `6eead2d55ee553878659213693f5b07a4a710c93` (tree `6f5686ca314f61a776789d752d6dcf55577c8bc7`; same as the published program tree), **185/185**, 0 skipped, nextest `d469362d-6061-4800-8a37-25d9bd46741a`.

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --lib --test editor_draft_navigation --test profiles_catalog \
  --test profile_subscription_filter_owner --test profile_subscription_settings \
  --test profile_subscription_refresh
```

The inputs and owner were synthetic; this is a mounted software keyboard replay, not native Gtk input, a real profile write, another platform, or independent CI.

### NSH Proxies search pairs the surface colors and keeps the field identifiable

On the old Linux GTK fixture source `60057108742c91297ea17692cb211679ce81a076`, both isolated sizes reached the actual Proxies page and showed its search control. A real XTEST input in the 720×480 window visibly put the synthetic word in that field, but the dark input text measured at most **1.353:1** against its background and the empty prompt **1.207:1**. The raw typed frame SHA-256 was `8989bee0adf10aca59e8dcaf06faf7722e4995a2312fd49e40c52c9465d8659c`; the same-frame crop/measurement receipt SHA-256 was `9b4bde735d87311e418b1d3de19999b19b2bf57b51f52768154a03361dcab471`. The old native run did not reach Select, Favorite or Details; OCR stopping was not a keyboard failure. Independently the old mounted search had no resolved card background, **0/1** in the selected case (one other did not run), `a3a3ee1f145aa2f6a400e6a0d65d4dec1e752f03` / `a2dccf345f21dd5c0ea1d36c4c36accdd88dc07b`, nextest `6e9471e8-dbfb-46da-bded-5ce0e5474173`.

The search field now pairs the card and card-foreground tokens for background, prompt and entered text, includes a two-pixel keyboard focus ring, and uses its existing localized prompt as the accessible name. There is no new label row or change to query, selection, sorting or owner scope. The same software mount verifies the paired background, named control, narrowing to Birch, clear-and-recover, and zero owner commands in dark 720×480 and light 1180×780. It does not substitute a color token for a post-fix native pixel measurement.

Exact source `16339bbee6098b2c0de1c291f713e9d2435020db` (tree `99d520e82b0ebc6ae7d29d851c8fdb1f14fb4b31`; same program tree as published), **159/159**, zero skipped, nextest `26df8248-c3c1-4248-a813-91940a1474f4`.

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --lib --test proxies_group_search --test proxies_favorite_keyboard \
  --test proxies_keyboard_readback --test proxies_grid --test proxies_order --test proxies_scope
```

Only the old native fixture's input and its measured low contrast, and the exact new software regressions, are recorded here. No new native contrast ratio, real nodes, Core, traffic, other platform or CI result is claimed.

### NSH Traffic distinguishes a chart slot from a recorded interval

The desktop history owner always projects 24 hourly slots, even if it has no recorded buckets. NSH now uses the owner's Today/Week presence flags to decide whether to show history and offer Clear. An explicitly recorded zero-byte interval still counts. A week-only snapshot no longer draws a placeholder Today chart.

On the old source plus the two new fixture assertions (`81e4e22af06bcd5c46685eb5ca9ea6f3940b81f7`, tree `2bc12613471bce188f954c0cff8a7cbccb20741a`), a forced recompilation followed by Nextest `03f771ed-6873-4bc9-af83-5cbbae53c8f2` failed both cases: the fully empty chart drew 25 rows instead of one empty-state row, and week-only data drew 28 rows instead of three. Candidate `11c9caa47d6e644d31b1cfd254e6cc673666a588` (tree `0fe593716f1176f6adadd6d67e8a83a6308cc4f7`) passed all six Traffic unit tests, including those same two assertions, in Nextest `c762f4cc-a2d0-41db-b72f-0d70dfb4574d` (144 other tests filtered). Published `f784c6b681f9213f8bc2915d614b43aafcb4534b` has the same `pages/traffic.rs` Git blob as the tested candidate: `f1256e7536947ecb9298688f529e4678540c25d2`.

Both test ELFs were named `infiltrator_nsh-259d06c47564c471` in the shared Cargo cache, but their SHA-256 digests differ: old `1cb752cc2d1a11e05724bfd6914d532b39cb31b0e6a0985547c6eff809e956c7` (23,997,728 bytes), fixed `e5dd14cd74e10eed292a05a6b571745c837639c2dcc8d1da6ef273b0cd3b2a6e` (23,996,360 bytes). A baseline invocation that reused the previous executable without rebuilding was discarded. When reusing a cache across checkouts, verify the compilation path before accepting the result.

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 1 --lib -E 'test(pages::traffic::tests)'
```

This exercises the page's history predicate and row projection with synthetic snapshots, under a private HOME/XDG and a no-socket policy. It does not exercise an actual window, a history clear or receipt, Slint, Android, a physical device, or VPN traffic.

### NSH 清空流量历史的两次确认不能跨越可见的来源更换

界面把第一击的审阅绑定在观察到的宿主和完整 CoreScope。若同一 generation 换了 session token，或已明确发布过空历史后才留下新的记录，必须重新确认。普通同源计量更新不应无端撤销确认。这里保护已观察到的变化，不声称可以探知两个快照之间不可见的“清空再积累”，也不证明异步重复提交或 Slint 已处理。

挂载旧回放 `e1ae3cb454d93f07431ab12bda933f97fa045e3c`（Nextest `e7031927-5fa2-4caf-bd41-ee5ac3a17461`）1/3：两种来源变化后，合成 owner 实际收到旧确认派发的清空命令；普通采样的正对照成立。相同三例对修复源 `37f4c04f84176316b42d62d6b6919a1d8c2d3935`（tree `a8c218e553146d91059b6991eacbc7e7293612a4`）**3/3，零跳过**（Nextest `03e634ec-4654-469d-a5e7-8718ce0860f3`）。实际测试 ELF SHA-256 从 `88d4f1d0311a01062ebccd08ec57ce20971cec510871d0731f75de212dc6f2d2` 变为 `8105baa326083e7ae4f8f1745eea37ba0e6520f665e427bf860c16d907fb6a7c`。只用合成宿主和内存历史，未读取或清除用户流量。

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 1 --test traffic_clear_scope
```

### NSH 场景锚点推进：6 项既有回归 + 4 项新增挂载行为测试

本批不改生产源码，只把已存在或有明确挂载行为的 NSH 场景登记进 parity 注册表，并新增挂载行为测试。NSH 场景锚点由 **14/60 推进到 24/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **11/60 implemented** 推进到 **21/60**。已登记的既有挂载回归覆盖：overview-reconnect-mask（`overview_watchdog`）、profiles-delete-confirm（`profiles_catalog`）、connections-details-drawer（`pilot_connections`）、logs-search-highlight（`logs_workbench`）、doctor-failure-recovery 与 doctor-repair-progress（`pilot_controls::lifecycle_recovery_panel_retries_the_same_repair_and_reads_the_owner_report`）。新增的 4 项由 3 个测试文件、9 条用例覆盖：`settings-lan-security`（LAN 安全行取反与 owner 回读 / owner 拒绝不翻转已发布策略）、`settings-port-conflict-repair`（共享修复意图与回读 / 拒绝保留已观测冲突）、`core-version-rollback-confirm`（Runtime 回滚武装确认、取消无写入、owner 拒绝到达通知并保留候选）、`dns-leak-alert`（共享一致结论渲染与探测派发、owner 拒绝保留既有事实、typed Unsupported 移除探测动作）。这些测试只消费 contract typed 意图（`SetLanSecurity`、`RepairPortConflicts`、`RollbackCore`、`TestDnsLeak`）与共享快照/投影，用合成 owner，不开网络、不写真实配置。

受影响 8 个测试二进制的统一批次 **58/58 通过，0 跳过**，Nextest `7ffc7781-fcca-45a5-8d3e-4bc3bb4ad5b8`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=203**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，40 格仍为 gap。另记录两处边界：NSH lib 有 4 条先有 clippy lint（`chunks_exact`、`large_enum_variant`、`collapsible_if`，非本批新增），默认特性 clippy 另被先有 `infiltrator-desktop` lint 阻断，本批测试目标本身无 clippy 发现；默认特性下挂载等待在高负载机上偶发超时，故统一证据用 `--no-default-features`。

### NSH 场景锚点推进：Rules 页 tracer 抽屉与反向覆盖编辑器

本批不改生产源码，新增 2 个挂载行为测试文件（6 条用例），把 Rules 页 tracer 抽屉与反向覆盖编辑器登记进 parity 注册表。NSH 场景锚点由 **24/60 推进到 26/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **21/60 implemented 推进到 23/60**（全量 manifest implemented 80→82、pending 40→38）。`rules-tracer-drawer` 覆盖 success/close/error：在挂载的 Rules Tracer 标签输入查询并提交 `SimulateRuleTrace`，渲染 owner 发布的决策链（匹配标题、本次模拟结果来源、规则求值阶段）；离开 tracer 标签关闭面板且不派发任何 owner 命令；owner 的 typed 拒绝到达状态行并保留查询草稿。`rules-override-editor` 覆盖 success/cancel/error：共享确认行由反向覆盖准备控件打开，`ApplyTracerRuleOverride` 携带精确的 rule_index、目标、原规则与来源栅栏到达 owner 并在成功后关闭确认，取消不写入任何命令，owner 拒绝后失败信息留在可重试的确认行上。测试只消费 contract typed 意图与共享快照/投影（决策链复用 contract `demo_fixture`），用合成 owner，不开网络、不写真实配置。

10 个场景锚点测试二进制的统一批次 **64/64 通过，0 跳过**，Nextest `791c51ef-7212-4f40-a79d-d4be9e1f7842`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=205**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 34 格与全量 38 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Settings TUN/VPN 权限面板与 Sync 快照恢复确认

本批不改生产源码，把 `settings-permission-panel` 复用既有挂载回归、`sync-restore-confirm` 新增挂载行为测试登记进 parity 注册表。NSH 场景锚点由 **26/60 推进到 28/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **23/60 implemented 推进到 25/60**（全量 manifest implemented 82→84、pending 38→36）。`settings-permission-panel` 覆盖 success/error/unsupported：挂载的 Settings TUN/VPN 权限面板在无命令时打开评审，只在确认后派发 `CheckVpnAuthorization`，渲染 owner 的已授权或被拒终态，遇不支持的 owner 时退役，并在非 Android 宿主上禁用控件（复用 `pilot_controls` 两条既有挂载回归）。`sync-restore-confirm` 覆盖 success/cancel/error：挂载的 Sync 快照恢复评审从快照行准备共享评审，确认携带精确身份提交 `ConfirmSnapshotRestore` 并渲染 owner 的 committed 回执，取消通过 `CancelSnapshotRestore` 释放评审，可重试的拒绝保留评审并在重试时使用同一身份。测试只消费 contract typed 意图与共享快照/投影/回执校验，用合成 owner，不开网络、不写真实快照或同步传输。

11 个场景锚点测试二进制的统一批次 **67/67 通过，0 跳过**，Nextest `1eb7c388-21a7-4428-905c-43e47a7529ba`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=207**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 32 格与全量 36 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Profiles 订阅过滤编辑器

本批不改生产源码，新增 1 个挂载行为测试文件（3 条用例），把 Profiles 订阅过滤编辑器登记进 parity 注册表。NSH 场景锚点由 **28/60 推进到 29/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **25/60 implemented 推进到 26/60**（全量 manifest implemented 84→85、pending 36→35）。`profiles-filter-editor` 覆盖 success/cancel/error：在挂载的 Profiles 页打开订阅过滤编辑器，应用携带精确 workspace 身份与草稿的 typed `SaveSubscriptionFilter` 意图并读取 owner 的 `SubscriptionFilterApplied` 报告；取消丢弃脏草稿而不向 owner 写入任何命令；owner 的 typed 拒绝到达编辑器状态行，失败编辑器保持挂载并保留重试入口。测试只消费 contract typed 意图与共享快照/投影/回执校验，用合成 owner，不开网络、不写真实订阅或配置。

12 个场景锚点测试二进制的统一批次 **70/70 通过，0 跳过**，Nextest `78ffdc2b-4f06-472c-99c8-3b482e344280`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=208**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 31 格与全量 35 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Profiles 多订阅聚合向导

本批不改生产源码，新增 1 个挂载行为测试文件（3 条用例），把 Profiles 多订阅聚合向导登记进 parity 注册表。NSH 场景锚点由 **29/60 推进到 30/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **26/60 implemented 推进到 27/60**（全量 manifest implemented 85→86、pending 35→34）。`profiles-aggregator-wizard` 覆盖 success/cancel/error：在挂载的 Profiles 页打开聚合向导，填写目标名称并预览，提交携带精确草稿的 typed `PreviewProfileAggregation`，读取 owner 的聚合报告后提交 typed `CreateAggregatedProfile` 并在接受后关闭向导；真实 Cancel 控件丢弃草稿而不向 owner 写入任何命令；owner 的 typed 拒绝到达向导错误行，失败向导保持挂载并保留重试入口。测试只消费 contract typed 意图与共享快照/投影/回执校验，用合成 owner，不开网络、不写真实订阅或配置。

13 个场景锚点测试二进制的统一批次 **73/73 通过，0 跳过**，Nextest `02b663e2-1917-4d3f-81e4-45cf4095a5e7`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=209**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 30 格与全量 34 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Proxies 多轮测速进度与取消

本批不改生产源码，新增 1 个挂载行为测试文件（1 条用例），把 Proxies 多轮测速进度/取消登记进 parity 注册表。NSH 场景锚点由 **30/60 推进到 31/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **27/60 implemented 推进到 28/60**（全量 manifest implemented 86→87、pending 34→33）。`speedtest-progress-cancel` 覆盖 success/cancel/error：success 与 cancel 复用既有 `speedtest_and_clear_active.rs` 中已挂载的测速带启动（typed `StartSpeedtest`）与运行中取消（typed `CancelSpeedtestRun`）回归；本批新增 error 用例，在挂载的 Proxies 页点击启动按钮后由合成 owner 拒绝该 typed 意图，验证拒绝到达 shell notice、测速带保持 owner 发布的相位（不产生本地乐观状态），且只提交一次。

15 个场景锚点测试二进制的统一批次 **77/77 通过，0 跳过**，Nextest `11182c6b-0193-4e25-a6af-a2b13e5d3f48`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=210**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 29 格与全量 33 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Profiles 快照恢复确认（编辑器历史行）

本批不改生产源码，新增 1 个挂载行为测试文件（3 条用例），把 Profiles 快照恢复确认的编辑器历史行路径登记进 parity 注册表。NSH 场景锚点由 **31/60 推进到 32/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **28/60 implemented 推进到 29/60**（全量 manifest implemented 87→88、pending 33→32）。`profiles-snapshot-restore-confirm` 覆盖 success/cancel/error：在挂载的 Profiles 页进入真实 Edit 编辑器并打开 Profile history 标签，点击历史行的 Review snapshot 发起 typed `PrepareSnapshotRestore`，在共享评审面板中确认提交携带精确身份与已审阅工作区的 `ConfirmSnapshotRestore` 并读取 owner 的 committed 回执；取消通过真实 Cancel 控件提交 `CancelSnapshotRestore` 释放评审并关闭面板；owner 的 typed 拒绝到达评审面板，评审保留并可重试同一身份（不改变已审阅工作区）。测试只消费 contract typed 意图与共享快照/投影/回执校验，用合成 owner，不开网络、不写真实快照或配置。

16 个场景锚点测试二进制的统一批次 **80/80 通过，0 跳过**，Nextest `b066a696-1295-48a5-a107-1a966307c7a1`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=211**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 28 格与全量 32 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Profiles 配置差异查看器（编辑器历史行）

本批不改生产源码，新增 1 个挂载行为测试文件（2 条用例），把 Profiles 配置差异查看器的编辑器历史行路径登记进 parity 注册表。NSH 场景锚点由 **32/60 推进到 33/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **29/60 implemented 推进到 30/60**（全量 manifest implemented 88→89、pending 32→31）。`profiles-diff-viewer` 覆盖 success/close：在挂载的 Profiles 页进入真实 Edit 编辑器并打开 Profile history 标签，点击历史行的 Diff 动作提交携带精确 profile 与快照身份的 typed `LoadSnapshotDiff`，渲染 owner 发布的差异摘要与行号范围（变更值不显示），再通过 Close 控件关闭视图且不产生新的 owner 写入。测试只消费 contract typed 意图与共享快照/投影/回执校验，用合成 owner，不开网络、不写真实快照或配置。

17 个场景锚点测试二进制的统一批次 **82/82 通过，0 跳过**，Nextest `06291f81-0091-4f23-acb0-7b58a1bbb532`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=212**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 27 格与全量 31 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：DNS Fake-IP 缓存清理确认

本批不改生产源码，新增 1 个挂载行为测试文件（5 条用例），把 DNS 页 Fake-IP 缓存清理确认的六条路径登记进 parity 注册表。NSH 场景锚点由 **33/60 推进到 34/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **30/60 implemented 推进到 31/60**（全量 manifest implemented 89→90、pending 31→30）。`dns-fake-ip-flush-confirm` 覆盖 success/cancel/error/retry/unsupported/stale：打开 DNS 页的真实清理确认，确认后提交 typed `ClearDnsCache` 并渲染 owner 发布的分目标清理结果、Close 关闭确认且不写入 owner、owner 拒绝到达失败状态并可用新操作身份重试、渲染 owner 的 typed unsupported 报告、外来回读到达后保留待完成操作的相关性与旧事实。测试只消费 contract typed 意图与共享快照/状态机/投影校验，用合成 owner，不接触真实解析器、内核实进程或宿主缓存。

18 个场景锚点测试二进制的统一批次 **87/87 通过，0 跳过**，Nextest `6ccb365e-e2d4-46a9-b002-04275d49599f`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=213**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 26 格与全量 30 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Shell 命令面板

本批不改生产源码，复用既有 `navigation_preview` 回归覆盖 success/cancel/empty，并新增 1 个挂载行为测试文件（3 条用例）覆盖 full-list/locale/refresh，把 Shell 命令面板登记进 parity 注册表。NSH 场景锚点由 **34/60 推进到 35/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **31/60 implemented 推进到 32/60**（全量 manifest implemented 90→91、pending 30→29）。`shell-command-palette` 覆盖六条路径：真实 shell 搜索控件打开与 Escape 取消、空态、键盘与指针打开真实本地页面、完整列出 15 个共享页面目的地且不含变更/外观命令、按 owner 发布语言渲染本地化标题与匹配文案、owner 镜像刷新后 palette 保持打开并采用新语言文案不残留旧行；所有用例零 owner 写入。测试只消费 contract 共享目录与共享文案/快照，用只读合成 owner，不开网络、不触发真实命令。

20 个场景锚点测试二进制的统一批次 **93/93 通过，0 跳过**，Nextest `7679b73d-eaa0-4088-84f9-e094c76b91e9`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=214**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 25 格与全量 29 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Proxies 分组展开

本批不改生产源码，新增 1 个挂载行为测试文件（2 条用例）覆盖 success/close/added/removed，并复用既有 `proxies_order` 回归覆盖 reorder，把 Proxies 分组展开登记进 parity 注册表。NSH 场景锚点由 **35/60 推进到 36/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **32/60 implemented 推进到 33/60**（全量 manifest implemented 91→92、pending 29→28）。`proxies-group-expanded` 覆盖五条路径：折叠分组按渲染修订提交 typed `SetGroupExpansion` 并渲染 owner 读回的成员、展开后提交折叠并隐藏成员、既有 `proxies_order` 的确认顺序与隐藏组回归、owner 镜像刷新增删分组时页面只呈现新清单且不追加 owner 写入。测试只消费 contract typed 意图与共享快照/修订校验，用合成 owner，不开网络、不接触真实代理节点或控制器。

22 个场景锚点测试二进制的统一批次 **96/96 通过，0 跳过**，Nextest `6b0553fe-b896-43d8-8a32-b54e58924e5a`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=215**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 24 格与全量 28 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Proxies 节点详情抽屉

本批不改生产源码，新增 1 个挂载行为测试文件（4 条用例）覆盖 success、close、unsupported、reorder、removed、error、retry，把 Proxies 的节点详情抽屉登记进 parity 注册表。NSH 场景锚点由 **44/60 推进到 45/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **41/60 implemented 推进到 42/60**（全量 manifest implemented 100→101、pending 20→19）。测试覆盖：展开成员从 owner 已发布 details 渲染全部 12 项观测事实（协议、端点、端口、加密、UDP、健康、最新延迟、RTT min/max/avg、出口 IP 与观测时间），折叠只关闭本地披露且不产生 owner 写入；details 源为 Unsupported 时渲染共享未观测/未测量词且不提供探测按钮；owner 重排 inventory 后打开的详情仍附着原成员、owner 移除成员后详情随之消失；探测按钮提交带渲染 Core 作用域的 typed `ProbeOutbound`（包含成员、渲染 inventory revision、已发布 test URL 与 timeout），owner 拒绝后显示失败 notice 且详情保持打开，同一控件重试再次提交完全相同的 typed 请求并更新为第二次拒绝文案。测试只消费 contract typed `ProbeOutbound` 意图与共享 details/inventory 读回、`detail_lines` 投影，通过合成 NshHost 与手动时钟驱动真实挂载界面。

34 个场景锚点测试二进制的统一批次 **134/134 通过，0 跳过**，Nextest `7ba60876-8048-4a43-a1db-06ee60d2b0fe`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation \
  --test settings_language_choice --test editor_large_document \
  --test profiles_script_sandbox --test profiles_script_export_review \
  --test proxies_node_detail_drawer
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=224**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 15 格与全量 19 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：脚本导出审阅

本批不改生产源码，新增 1 个挂载行为测试文件（5 条用例）覆盖 success、cancel、error、retry、pending、unsupported、locale，把 Editor 的脚本导出审阅登记进 parity 注册表。NSH 场景锚点由 **43/60 推进到 44/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **40/60 implemented 推进到 41/60**（全量 manifest implemented 99→100、pending 21→20）。测试覆盖：Review export 发送带渲染 Core 作用域的 typed `PrepareScriptExport`（不含 profile/YAML 的非作用域指令 DSL 草稿）并在 owner 合成期间显示导出中文案；owner `ScriptExportPrepared` 打开审阅并显示说明、文件名与校验和，且审阅打开时拒绝第二次 prepare；Save 发送携带审阅身份的 typed `SaveScriptExport`，owner `ScriptExportSaved` 渲染已导出结果与真实路径；Close 从审阅发送 typed `CancelScriptExport` 且从未写入 artifact，owner 单元回执后返回未观测报告；owner 准备拒绝显示失败且 Retry 重复同一 typed prepare；owner Unsupported 拒绝显示原因且不提供 Retry；切换已发布语言后界面拷贝翻译且审阅状态与其确认/关闭动作保留。测试只消费 contract typed 意图与 `ScriptExportReview`/`ScriptExportSaved`/`ScriptExportPrepared` 读回及共享脚本工作台与投影，通过合成 NshHost 与手动时钟驱动真实挂载界面。

33 个场景锚点测试二进制的统一批次 **130/130 通过，0 跳过**，Nextest `dd850904-0130-44ac-80cb-f1ab576ffc4a`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation \
  --test settings_language_choice --test editor_large_document \
  --test profiles_script_sandbox --test profiles_script_export_review
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=223**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 16 格与全量 20 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：脚本沙盒控制台

本批不改生产源码，新增 1 个挂载行为测试文件（2 条用例）覆盖 unknown、success、error、retry、pending、clear、presets、locale，把 Editor 的脚本沙盒控制台登记进 parity 注册表。NSH 场景锚点由 **42/60 推进到 43/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **39/60 implemented 推进到 40/60**（全量 manifest implemented 98→99、pending 22→21）。测试覆盖：初始未观测报告明确显示未观测；点击内置预设后脚本编辑器载入对应代码；点击运行发送带渲染 Core 作用域的 typed `RunScriptSandbox`（携带预设、脚本代码与输入 YAML）并在等待 owner 时显示运行中文案；owner 返回 `ScriptSandboxRun` 后渲染成功报告（引擎/能力/指令/日志/输出预览）；owner 拒绝后显示失败原因且 Retry 重复同一 typed 请求；Clear 发送 `ClearScriptSandbox`，owner 返回清空回执后恢复未观测报告；切换已发布语言后界面拷贝翻译且脚本与输入 YAML 草稿保持不变。测试只消费 contract typed 意图与 `ScriptRunResult`/`ScriptClearReceipt`/`ScriptSandboxSnapshot` 读回、领域内置预设及共享脚本工作台与投影，通过合成 NshHost 与手动时钟驱动真实挂载界面。

32 个场景锚点测试二进制的统一批次 **125/125 通过，0 跳过**，Nextest `4574bb25-f111-4199-9898-6569502eaa67`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation \
  --test settings_language_choice --test editor_large_document \
  --test profiles_script_sandbox
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=222**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 17 格与全量 21 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：编辑器大文档窗口

本批不改生产源码，新增 1 个挂载行为测试文件（2 条用例）覆盖 success，把 Editor 的大文档有界窗口登记进 parity 注册表。NSH 场景锚点由 **41/60 推进到 42/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **38/60 implemented 推进到 39/60**（全量 manifest implemented 97→98、pending 23→22）。`editor-large-document-window` 覆盖成功路径：owner 发布 4,000 行文档后编辑器标题报告完整行数，实际 editor 只渲染有界的可见行窗口（首行与少量 filler 行，绝不渲染文末）；将光标移到文档末尾时窗口跟随，末行被渲染而首行离开窗口，语义输入值仍保持完整原文；编辑文末后送出带渲染 Core 作用域的 typed `SaveProfileDocument`，携带完整 4,000 行编辑后内容与 owner 工作区身份，owner 返回 `ProfileDocumentSaved` 回执后界面显示已提交且不再有未保存草稿。测试只消费 contract typed 意图与 `ProfileDocumentSaved`/`ProfileDocumentSnapshot` 读回，通过合成 NshHost 驱动真实挂载界面。

31 个场景锚点测试二进制的统一批次 **123/123 通过，0 跳过**，Nextest `22107314-9ad5-4fff-8023-5d3d93f8706c`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation \
  --test settings_language_choice --test editor_large_document
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=221**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 18 格与全量 22 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：设置语言选择

本批不改生产源码，新增 1 个挂载行为测试文件（3 条用例）覆盖 success/error/retry/refresh/focus，把 Settings 语言切换登记进 parity 注册表。NSH 场景锚点由 **40/60 推进到 41/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **37/60 implemented 推进到 38/60**（全量 manifest implemented 96→97、pending 24→23）。`settings-language-choice` 覆盖五条路径：显示 owner 已发布语言选项，按下未选项发送带渲染 Core 作用域的 typed `SetLanguage`，owner 读回后渲染新 locale 文案与选中态；owner 拒绝后发布 failure 与 `can_persist=false`，失败行显示且选项禁用；刷新读回恢复可持久化后重新启用，并经同一选项重试成功、清除 notice；Tab 键盘焦点给未选中选项可见焦点环，Enter 触发同一 typed 意图。测试只消费 contract typed 意图与共享 `LanguageSettingsSnapshot` 读回，用合成 NshHost 与手动时钟，不写任何真实设置文件。

30 个场景锚点测试二进制的统一批次 **121/121 通过，0 跳过**，Nextest `e2671c74-6cf2-4b2e-b209-37fd6bfd66d5`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation \
  --test settings_language_choice
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=220**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 19 格与全量 23 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：运行遥测观测

本批不改生产源码，新增 1 个挂载行为测试文件（4 条用例）覆盖 unknown/zero/error/stale/refresh/locale，把运行遥测观测登记进 parity 注册表。NSH 场景锚点由 **39/60 推进到 40/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **36/60 implemented 推进到 37/60**（全量 manifest implemented 95→96、pending 25→24）。`runtime-telemetry-observation` 覆盖六条路径：未观测速率渲染为「—」且读回文本不含伪造的 `0`；owner 发布 `Current(0)` 后渲染 `0 B/s` 与连接数 `0`；owner 发布新速率并经 500ms 镜像轮询后替换旧值；`Stale` 值保留原数值并附共享失效标记与 owner 的 `rate_failure` 原因；切换已发布语言（`en-US`→`zh-CN`）后标签、失效标记与失败原因文案随 locale 切换。测试只消费 contract `ShellObservation`/`ShellReadoutSnapshot` 与共享 `rate_copy`/`count_copy`/`rate_status` 投影，用合成只读 owner，不发送任何命令。

29 个场景锚点测试二进制的统一批次 **118/118 通过，0 跳过**，Nextest `db8553b5-b8ec-44d7-a427-169c4241ac3b`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent --test runtime_telemetry_observation
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=219**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 20 格与全量 24 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Overview 卡片重排

本批不改生产源码，新增 1 个挂载行为测试文件（1 条 owner 拒绝用例）覆盖 cancel 路径，并按既有 `overview_layout_intent.rs` 的移动、边界禁用、重置与锁定回归复用 success/cancel，把 Overview 卡片重排登记进 parity 注册表。NSH 场景锚点由 **38/60 推进到 39/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **35/60 implemented 推进到 36/60**（全量 manifest implemented 94→95、pending 26→25）。`overview-card-reorder` 覆盖路径：以渲染 Core 作用域发送 typed `MoveOverviewCard`，owner 拒绝后 shell notice 显示失败原因、已发布卡片顺序保持不变且不再追加写入；清除拒绝后再次移动通过 `OverviewLayoutApplied` 读回新顺序并清除 notice；既有回归继续覆盖移动读回、边界移位禁用、`ResetOverviewCardOrder` 恢复默认顺序，以及 owner 锁定布局后全部移动禁用直到解锁。测试只消费 contract typed 意图与共享 `OverviewLayoutSnapshot` 读回，用合成 owner，不启动内核或网络。

28 个场景锚点测试二进制的统一批次 **114/114 通过，0 跳过**，Nextest `4bce01c7-4ba7-45d5-bfc5-1be115a10b5f`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor --test overview_card_reorder \
  --test overview_layout_intent
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=218**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 21 格与全量 25 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：DNS Hosts 映射编辑器

本批不改生产源码，新增 1 个挂载行为测试文件（7 条用例）覆盖 success/cancel/error/retry/migration/stale/empty/unsupported，把 DNS Hosts 映射编辑器登记进 parity 注册表。NSH 场景锚点由 **37/60 推进到 38/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **34/60 implemented 推进到 35/60**（全量 manifest implemented 93→94、pending 27→26）。`dns-hosts-editor` 覆盖八条路径：打开映射表单后提交新增行，以渲染 Core 作用域发送 typed `ApplyDnsSettings`（expected_profile/expected_hosts/hosts 预算精确），并渲染 owner 读回摘要与已保存状态；Cancel and discard draft 丢弃脏草稿且不写 owner；owner 拒绝后界面显示失败原因、保留草稿，再次 Apply 成功；预览 legacy 映射并以 `remove_legacy_hosts` 迁移；stale 读回使编辑器进入不可编辑的失败态、Apply 禁用且不写 owner，取消后重开显示最新映射；空 profile 下 Apply 禁用；unsupported 观测显示 owner 原因且不写 owner。测试只消费 contract typed 意图与共享 `DnsHostsEditor`/`summary`/`feedback`/`legacy_hint` 投影，用合成 owner，不读写真实 hosts 文件。

26 个场景锚点测试二进制的统一批次 **110/110 通过，0 跳过**，Nextest `ea018b4f-5270-487e-9f6e-049544478347`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope \
  --test dns_hosts_editor
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=217**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 22 格与全量 26 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

### NSH 场景锚点推进：Logs 脱敏日志导出

本批不改生产源码，新增 1 个挂载行为测试文件（5 条用例）覆盖 success/cancel/error/retry/pending/unsupported/filtered，并复用既有 `log_export_scope` 与 `log_export_pending_scope` 回归覆盖 stale/scope，把 Logs 脱敏日志导出登记进 parity 注册表。NSH 场景锚点由 **36/60 推进到 37/60**，`cross_surface_manifest.tsv` 对应 NSH 格由 **33/60 implemented 推进到 34/60**（全量 manifest implemented 92→93、pending 28→27）。`logs-redacted-export` 覆盖八条路径：pending 阶段隐藏操作按钮、Prepare 后审阅 owner 发布记录数/字节、确认保存提交精确身份并渲染回执路径、Cancel 走 typed `CancelLogExport` 丢弃并关闭、保存失败保留同一身份 Retry、unsupported 失败本地关闭且不再写入 owner、活跃查看过滤下仍按 owner 固定缓冲快照导出，以及换 Core 会话退役评审与迟到旧作用域回执不得覆盖替换评审。测试只消费 contract typed 意图与共享状态机/投影/回执校验，用合成 owner，不开网络、不写真实文件。

25 个场景锚点测试二进制的统一批次 **103/103 通过，0 跳过**，Nextest `d082cfed-b0c6-4c02-a943-92ecc936d63d`：

```sh
cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features \
  --build-jobs 2 --test-threads 4 --no-fail-fast \
  --test overview_watchdog --test profiles_catalog --test pilot_connections \
  --test logs_workbench --test pilot_controls --test settings_lan_port_intent \
  --test core_version_rollback --test dns_leak_alert --test rules_tracer_drawer \
  --test rules_override_editor --test sync_restore_confirm \
  --test profile_filter_editor_confirm --test profile_aggregator_wizard_confirm \
  --test speedtest_and_clear_active --test speedtest_progress_cancel_error \
  --test profiles_snapshot_restore_confirm --test profiles_diff_viewer \
  --test dns_fake_ip_flush_confirm --test navigation_preview \
  --test shell_command_palette --test proxies_order \
  --test proxies_group_expanded --test logs_redacted_export \
  --test log_export_scope --test log_export_pending_scope
```

`scripts/parity/resolve_surface_evidence.py` 以编译 catalogue 与合并的 nextest discovery 全量复跑 **status=pass、registry=True、discovery=True、anchors=216**；line、import、typed-state、implicit-state、parity、closure、test-policy 守卫均 0 findings，`cargo fmt -p infiltrator-nsh --check` 0。本批证据同样是**挂载行为**证据，不是像素或真机证据：standard/compact 双视口真实像素回执仍缺，NSH 场景 23 格与全量 27 格仍为 gap。NSH lib 4 条先有 clippy lint 与默认特性 `infiltrator-desktop` lint 阻断均非本批新增，新测试文件本身无 clippy 发现。

## 续轮：原生捕获后端、Proxies owner 搜索与旗帜几何

本批完成三条同阶段切片（b431–b433），并在同一固定树上完成一次统一验收：

- **原生捕获后端与共享夹具（b431）**：`infiltrator-nsh` 在 Linux `desktop-backend + capture-tools` 下接入真实 GTK 捕获驱动，等待窗口尺寸与稳定帧后执行真实输入/按压；`Changed` 结果比较过滤前后结果锚点可见并集的像素差（搜索输入不包含在锚点内），区域裁剪到视口内圈并排除最外 1px 合成器边框差异。`CaptureHost` 仅回答确定性的 `ApplyOutboundUiPreference(SetSearchQuery)`，以 revision 递增、`is_confirmed_by` 校验并保留 `show_hidden_groups` 后返回 `OutboundUiPreferencesApplied`，其余写入一律拒绝为 `Unsupported`，不触碰真实 Core 或用户配置。共享演示夹具从 Slint 迁移到 `infiltrator-composition::capture_fixtures`，由 Slint 与 NSH 共同消费；并修正 `demo_pages` 六条连接与真实 `project_connection` 不一致的端点字段（`destination_host` 裸主机、`host` 为带端口显示端点），恢复 compact 真实像素下的搜索高亮。新增 `scripts/capture-nsh-matrix.sh`（隔离 KWin+niri、PID/window 身份绑定、`CAPTURE_READY`/`CAPTURE_FAILED` 原子标记），并在结构门登记 NSH 捕获矩阵。`cross_surface_manifest.tsv` 的 Connections/Rules 三格 NSH `pending→implemented`（NSH implemented 42→45，总 implemented 101→104、pending 19→16）。
- **Proxies owner-backed 搜索（b432）**：新增 `pages/proxies_search.rs`，以 typed `State/Phase/Delivery/Queued` 显式表达单飞、最新输入排队、拒绝重试与旧激活/旧 scope 退役；查询写入只走 revision-fenced `SetSearchQuery`，行过滤与高亮只读取 owner 发布偏好。新增 `tests/proxies_search_highlight.rs` 4 条挂载场景测试（success/empty/clear/error/retry/refresh）并迁移既有 Proxies 键盘/收藏/范围回归。NSH 场景锚点 45→46（anchors 224→225），`proxies-search-highlight` NSH manifest `pending→implemented`（NSH 46/60 implemented，总 105/120、pending 15）。
- **旗帜牌 4:3 零圆角（b433）**：`flag_plate(code, plate_label, side)` 固定按 `side * 3 / 4` 高度渲染 4:3 满幅矩形，解析旗帜与回退共用同一几何，无圆角/裁剪/边框；Overview 卡片、仪表盘与 Proxies 列表共 5 处调用点迁移到共享 helper，并新增纯函数高度单测。

**验证证据（L）**：

- `infiltrator-slint` 库 nextest **40/40 通过、0 跳过**（`6c50f920-d0e2-496b-8f68-946357786dbc`），覆盖共享夹具迁移后的 Slint 代码路径。
- `infiltrator-nsh` 定向 nextest **209/209 通过、0 跳过**（`7199cfc1-fde9-4f10-8d76-96fa13cc5fb8`），含 Proxies 搜索 4 条新场景测试、迁移后的 Proxies 回归与 `flag_plate_height_keeps_the_4_3_rectangle`。
- `infiltrator-composition` capture fixture 测试 **3/3 通过**（`68e6c850-2488-425b-80d7-f37cf72405f1`），含 demo 连接端点一致性断言；NSH capture driver 单测 **4/4 通过**（`c5c53173-ead0-4909-998c-fcc3e80c0989`）。
- 官方双视口交互验收：
  ```sh
  bash scripts/parity/accept-surface-interactions.sh \
    'connections-search-highlight,logs-search-highlight,rules-search-highlight,proxies-search-highlight,connections-close-all-confirm' \
    --surfaces nsh
  ```
  **certified 10/10 cells（5/5 business/surface）**，26 个场景捕获全部成功（10 个交互 + 16 个 route-only 基线/复采），receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，resolver `status=pass registry=True discovery=True anchors=225`。运行目录 `.evidence/runs/20261221T171026Z_2667095`，捕获目录 `.evidence/captures/nsh/20261221T172245Z_ce642ec2d878_dirty_2801817`，源码指纹 `12df5a18747e8c13e2f0e65aea5cc3ea50342c759ffa9488ee71ed11e44b5596`，构建 `bed0ec484b1590edb28ea80a7665defe135f581ceab3b0d0d83db4f6a095fe12`。首轮验收 9/10 暴露 compact 结果区域贴窗口底边时计入 1px 合成器边框差异；裁剪到视口内圈后复跑全部通过。
- 静态门：line/import/stdout/typed-state/implicit-state/flag-plate（catalog 258 flags）/test-layout/parity-coverage/closure/doc-governance/parity-reference/capture-corpus-integrity/mod-rs 均 0 findings，`cargo fmt` 干净。

**诚实边界**：这次认证仅覆盖 Linux x86_64 隔离合成栈上的当前 5 项 NSH 业务；`.evidence/corpora/0.81/nsh/manifest.tsv` 全量语料尚未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 只做了夹具迁移与库测试，没有新增 Slint 像素验收；旗帜 4:3 几何没有单独 before/after 双视口像素度量或 Overview 专项回执，只完成 helper 单测与结构门，以及包含当前 Proxies 旗帜渲染的上述验收帧。本记录不代表真机、其他桌面平台或发布认证。

## 续轮：NSH Overview 拓扑五阶段下钻（b434）

- **功能与共享契约**：`crates/infiltrator-nsh/src/pages/overview_topology.rs` 从 owner 发布的 `snapshot.traffic_topology` 渲染共享五阶段链 `Inbound→Sniffer→RuleSet→ProxyGroup→Outbound`、流链路指示和 owner 节点详情；阶段标题由共享 surface locale 的 5 个 `overview_topology_stage_*` 键提供，active 节点/链路只消费快照事实。阶段按钮经共享 `infiltrator_presentation::traffic_topology_projection::page_for_stage` 映射到 Settings/Rules/Proxies 并只调用本地 `nav::push_from`，不提交任何业务写入；非 drawable 快照（Unknown/Failed/Unsupported）只显示状态行且不提供阶段按钮。共享演示夹具 `infiltrator-composition::capture_fixtures::demo_baseline` 发布 `TrafficTopologySnapshot::demo_fixture()`，供 Slint 与 NSH 共用。
- **捕获驱动**：`crates/infiltrator-nsh/src/capture/gtk.rs`（PageDown 注入拆至 `capture/keyboard.rs`）在跨页下钻后不再用旧页面的 ready 控件阻断 Awaiting；目标控件因视口裁剪未挂载时，通过窗口上的真实 `EventControllerKey` PageDown 路径滚动并重试（显式 `StepError::{NeedsScroll,Failed}`、Waiting 的 `scroll_attempts` 上限 8），随后才执行按压。因此 compact 视口也能从 Overview 顶部滚动到拓扑卡片并完成真实下钻。
- **场景与注册表**：新增 `crates/infiltrator-nsh/tests/overview_topology_drilldown.rs` 3 条挂载测试：阶段按钮打开共享目标页并经 Back 返回且零 owner 写入；owner 更新的连接数/阶段详情流入渲染且零写入；非 drawable 快照不提供阶段下钻。`capture/scenario.rs` 新增 `OverviewTopologyDrilldown`（按压 `overview-topology-stage-rule_set`，结果锚定 `rules-viewport`）及单测。`feature_evidence.tsv` 全量 anchors 225→226、NSH 场景 46→47；`cross_surface_manifest.tsv` 的 `overview-topology-drilldown` NSH `pending→implemented`（NSH implemented 46→47/60、总 implemented 106/120、pending 15→14）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test overview_topology_drilldown`：**174/174 通过、0 跳过**（`25f29f4f-a1b0-4b4e-9198-700072975527`）。
  - 隔离诊断捕获 `overview-topology-drilldown-standard,overview-topology-drilldown-compact` 两条均 pass（`.evidence/captures/nsh/20261221T181607Z_c53a26604aad_dirty_3283771`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'overview-topology-drilldown' --surfaces nsh
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功（2 个交互 + 4 个 route-only 基线/复采），receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、anchor_results application/nsh 均 ok；standard bounds `240,224,939,555` / changed pixels `278427`，compact bounds `64,224,655,255` / changed pixels `89458`，noise pixels 均 0。运行目录 `.evidence/runs/20261221T185111Z_3588709`，捕获目录 `.evidence/captures/nsh/20261221T185204Z_c53a26604aad_dirty_3595668`，源码指纹 `818a138ad109152a4bd5661b06f8da2c85799436fc2ef3ad43de4a72a9141433`，构建 `35bebd3e8fefe3c8601b033d03b86d9847657125d7601b3f05a35f3594fd2ed2`。
  - 静态门：line/import/stdout/typed-state/implicit-state/shared-copy/i18n/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `overview-topology-drilldown` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅通过共享演示夹具获得 topology 数据，未做本轮 Slint 像素验收；拓扑阶段按钮是本地导航，不代表真实 Core 写入、真机、其他平台或发布认证。

## 续轮：NSH Runtime 速度测试详情与历史对比（b435）

- **功能与共享契约**：新增 `crates/infiltrator-nsh/src/pages/runtime_speedtest.rs` 并由 `pages/runtime.rs` 挂载。Runtime 速度测试卡片只消费 owner 发布的 `snapshot.speedtest`：详情模态用共享 `infiltrator_presentation::speedtest_detail_projection::{project_details,listing}` 渲染多轮探测行、延迟与失败/不可用原因；历史模态用共享 `infiltrator_presentation::speedtest_summary_projection::{history_lines,metrics_label}` 按最新在前渲染历史记录，无记录时显示共享 `speedtest_history_empty` 空态。唯一本地状态是显式 typed `SpeedtestDialog::{Closed,Details,History}`，打开/关闭只切换本地模态，不提交任何 owner 写入；文案沿用既有共享 surface locale 键，无新增设计资源身份。
- **共享夹具**：`crates/infiltrator-composition/src/capture_fixtures/demo_baseline.rs` 为演示快照补充两条 `recent_history` owner 历史记录（scope 为 `OutboundProbeBatchScope::All`、含平均延迟/抖动），供捕获展示共享历史投影。
- **场景与注册表**：新增 `crates/infiltrator-nsh/tests/speedtest_details_modal.rs` 4 条挂载测试：详情 success/close 零写、owner Unsupported 原因与后续刷新读回、历史 success/close 零写、历史显式 empty 态。`capture/scenario.rs` 将 `SpeedtestDetailsModal`/`SpeedtestHistoryComparison` 从 `None` 接入显式计划（分别按压 `runtime-speedtest-details-open`/`runtime-speedtest-history-open`，锚定 `runtime-speedtest-details`/`runtime-speedtest-history`）并加单测。`feature_evidence.tsv` 全量 anchors 226→228、NSH 场景 47→49；`cross_surface_manifest.tsv` 的 `speedtest-details-modal`/`speedtest-history-comparison` NSH `pending→implemented`（NSH implemented 47→49/60、总 implemented 106→108、pending 14→12）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test speedtest_details_modal --test speedtest_and_clear_active --test speedtest_progress_cancel_error`：**179/179 通过、0 跳过**（`9815b845-ae1a-4395-8569-59dc032ef19d`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`78be2b28-709e-4efe-9e5a-bb7607f9bc14`）。
  - 隔离诊断捕获 `speedtest-details-modal-standard,speedtest-details-modal-compact,speedtest-history-comparison-standard,speedtest-history-comparison-compact` 4 条均 pass（`.evidence/captures/nsh/20261221T191704Z_40f9553cdfa9_dirty_3784195`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'speedtest-details-modal,speedtest-history-comparison' --surfaces nsh --replicates 2
    ```
    **certified 4/4 cells（2/2 business/surface pairs）**，8 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、anchor_results infiltrator-application/nsh/presentation 均 ok；details standard bounds `1,1,1178,778` / changed pixels `210801`、compact `1,1,718,478` / `152362`；history standard `1,1,1178,778` / `208281`、compact `1,1,718,478` / `151257`；noise pixels 均 0（模态全窗变暗故 bounds 为整窗内圈）。运行目录 `.evidence/runs/20261221T191950Z_3816638`，捕获目录 `.evidence/captures/nsh/20261221T192858Z_40f9553cdfa9_dirty_3907819`，源码指纹 `4b250dec96e3bd7431b1244972a2d3cdc40862233dc2a661d03c08267296f6a2`，构建 `53d9286b7f8953dd2e4ba09027c60f2452480ba36936d0e10f2308e046eb8076`。
  - 静态门：line/import/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `speedtest-details-modal` 与 `speedtest-history-comparison` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅通过共享夹具获得 `recent_history` 数据并保留既有投影与场景测试，未做本轮 Slint 像素验收；详情/历史模态是只读投影与本地开关，不代表真实探测执行、真实 Core 写入、真机、其他平台或发布认证。

## 续轮：NSH Proxies 策略组顺序审阅接入共享 typed 编辑器（b436）

- **共享能力**：`lurker_ui_presentation::proxy_group_order_editor::ProxyGroupOrderEditor` 新增 `move_group_within(id, direction, visible)`，按可见组序列移动草稿并在隐藏组位置保留槽位；共享单测 `visible_move_skips_hidden_groups_without_losing_their_slots` 覆盖跳过隐藏组、边界拒绝与基线保持。
- **NSH 接入**：新增 `crates/infiltrator-nsh/src/pages/proxies_group_order.rs` 并由 `pages/proxies.rs` 挂载。`Observation` 从 owner 发布的偏好与清单派生完整基线、引擎顺序与可见顺序；`Review` 只保留本地 `active` 与期望偏好 revision，草稿、清单围栏、pending token 与失败都归共享 `ProxyGroupOrderEditor` 所有。组头箭头改为打开并编辑 typed 审阅草稿，审阅条渲染草稿顺序、Apply/Retry、Reset、Cancel 与脱敏失败原因（复用共享 `proxies_reorder_*` 与既有按钮文案键）；确认通过 `dispatch_local` 提交 revision-fenced `ApplyOutboundUiPreference(ReorderGroups)` 并校验 `OutboundUiPreferencesApplied` 关联回执；清单或偏好变化使草稿陈旧并阻止提交。旧的直接 `group_move_intent` 与 `GroupOrder::moved` 已删除，`proxies_order.rs` 提供 `all_ids`/`engine_order`。
- **场景与注册表**：`tests/proxies_order.rs` 重写为 4 条挂载测试：成功提交并保持隐藏组、取消丢弃草稿且零写、拒绝后保留草稿并重试相同意图、owner 清单变化后标记陈旧并拒绝提交；`proxies_order_tests.rs` 覆盖 Observation/Review 单元回归；`capture/scenario.rs` 为 `ProxiesGroupReorder` 接入显式计划（按压 `proxies-group-up-AUTO`，锚定 `proxies-order-review`）并加单测。`feature_evidence.tsv` 将 proxies-group-reorder NSH scenario `pending→anchored`，并将 proxies-group-expanded 引用的旧测试名更新为新的挂载测试（全量 anchors 228→229、NSH 场景 49→50）；`cross_surface_manifest.tsv` 的 proxies-group-reorder NSH `pending→implemented`（NSH implemented 49→50/60、总 implemented 108→109、pending 12→11）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p lurker-ui-presentation --lib proxy_group_order_editor`：**5/5 通过**（`fd9558eb-5c49-4fb7-b610-d8397414ada7`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test proxies_order --test proxies_group_expanded --test proxies_group_search --test proxies_layout_intent --test proxies_scope --test proxies_node_detail_drawer --test proxies_search_highlight --test proxies_favorite_keyboard --test proxies_keyboard_readback`：**205/205 通过、0 跳过**（`790e8ee6-acb6-4e05-bb0b-7d49bf3ed728`）。
  - 隔离诊断捕获 `proxies-group-reorder-standard,proxies-group-reorder-compact` 两条均 pass（`.evidence/captures/nsh/20261221T201238Z_01ba82a497cf_dirty_97995`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'proxies-group-reorder' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空、anchor_results infiltrator-application/nsh/lurker-ui-presentation 均 ok；standard bounds `256,290,908,155` / changed pixels `85455`，compact bounds `80,33,624,155` / `28243`，noise pixels 均 0。运行目录 `.evidence/runs/20261221T210626Z_649010`，捕获目录 `.evidence/captures/nsh/20261221T210713Z_01ba82a497cf_dirty_654029`，源码指纹 `8a3b9770671c5898a6f1bba98fe227ad1f171351413ade7c3b4bb50fa46b1039`，构建 `ae9c627b7c644576d4623f5fb71ae0d2cf33cc4fc69edeaaa0a791aee01d1a67`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `proxies-group-reorder` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅通过共享编辑器获得新的可见移动能力与单测，未做本轮 Slint 像素验收；策略组顺序审阅只写 owner 偏好并消费关联回执，不代表真实代理内核重排、真机、其他平台或发布认证。

## 续轮：NSH Sync 冲突解决本地审阅（b437）

- **事实面**：`crates/infiltrator-nsh/src/pages/sync.rs` 把原冲突行上的两个直排按钮改为本地 typed 披露。`ConflictReview::{Collapsed,Open}` 显式枚举只表达本地展开/收起——冲突事实一律从 owner 发布的 `ready_page.conflict` 读取，本地不保留第二份业务真源。折叠态渲染 `sync-conflict-open` 打开按钮；展开态渲染 `sync-conflict-detail` 详情面板（标题、提示、冲突行经共享 `sync_projection::conflict` 投影）与 `sync-conflict-keep-local`/`sync-conflict-take-remote`/`sync-conflict-cancel` 三个动作。保留本地/采用远端经 `action_allowed` 门控后 `dispatch_intent` 提交 typed `ResolveConflictKeepLocal`/`ResolveConflictTakeRemote`；取消只把枚举回落到 `Collapsed`，不清空冲突；owner 发布冲突消失时 `effect` 复位枚举。文案复用既有 `sync_conflict_title`/`sync_conflict_hint`/`sync_conflict_keep_local`/`sync_conflict_take_remote`/`btn_cancel` 键，无新增 i18n。
- **场景与注册表**：`capture/scenario.rs` 为 `SyncConflictResolver` 接入显式计划（`SYNC_CONFLICT_OPEN` 按压 `sync-conflict-open`，锚定 `sync-conflict-detail`）并加单测 `sync_conflict_plan_opens_the_local_review`。新增 `crates/infiltrator-nsh/tests/sync_conflict_resolver.rs` 4 条挂载测试：保留本地成功并随 owner 清空而收起、采用远端成功并随 owner 清空而收起、取消延迟且零写、owner 拒绝经 shell 通知可见且冲突保持可见。`feature_evidence.tsv` 将 sync-conflict-resolver NSH scenario `pending→anchored`（全量 anchors 229→230、NSH 场景 50→51）；`cross_surface_manifest.tsv` 对应 NSH `pending→implemented`（NSH implemented 50→51/60、总 implemented 109→110、pending 11→10）。
- **捕获驱动修复**：`capture/gtk.rs` 的 `press` 在激活前新增视口相交校验（`bounds_in` + `clip_to_viewport`）。GTK 的 `is_visible()`/`is_mapped()` 不反映滚动裁剪——Sync 冲突块位于长滚动页底部，原逻辑会在视口外按压 `sync-conflict-open`，使详情面板落在 y=904、被 `clip_to_viewport` 判空而无法 settle。修复后驱动先真实 PageDown 滚动到目标与视口相交再按压。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test sync_conflict_resolver --test sync_backup_controls --test sync_backup_observation --test sync_restore_confirm --test speedtest_details_modal --test proxies_order --test pilot_sync`：**202/202 通过、0 跳过**（`ce5f3151-5a29-4bd1-a064-7ba65cc6f8f4`）。
  - 文案键修正后复跑 `--test sync_conflict_resolver`：**4/4 通过**（`165f0826-10ba-45c6-bbbe-b2e434051b39`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**6/6 通过**（`81e03a32-90c0-4aea-8547-dbb8e7937d68`，含新增 sync-conflict 计划单测）。
  - 隔离诊断捕获 `sync-conflict-resolver-standard,sync-conflict-resolver-compact` 两条均 pass（`.evidence/captures/nsh/20261221T215104Z_9523af5a1bfd_dirty_934481`，standard anchor `256,695,908,84`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'sync-conflict-resolver' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空；standard bounds `256,695,908,84` / changed pixels `72096`，compact bounds `80,395,624,84` / `52139`，noise pixels 均 0。运行目录 `.evidence/runs/20261221T215301Z_941616`，捕获目录 `.evidence/captures/nsh/20261221T215718Z_9523af5a1bfd_dirty_959521`，源码指纹 `3f549588a3584fd6fb4a55c648973d9a2b409cd24cb3f3ac48f20db88a4059e5`，构建 `3f8ce1ff7ab11e3c01b6bad3235a20e267ae095fe4e63c269de44cdef7c57a21`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `sync-conflict-resolver` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享同步冲突 owner 事实与演示夹具，未做本轮 Slint 像素验收；冲突审阅只提交 typed owner 意图并消费读回，不代表真实 WebDAV 同步、Core 写入、真机、其他平台或发布认证；捕获驱动视口相交修复属捕获基础设施，不改动产品 UI 语义。

## 续轮：NSH Rules 列表编辑器接入共享 typed 草稿与投影（b438）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/rules_list_editor.rs` 并从 `pages/rules.rs` 挂载，替换旧的 inline `commit_button`。草稿、行身份、来源围栏与保存阶段全部归共享 `RuleListEditor` 所有；状态行与变更预览直接消费共享 `infiltrator_presentation::rule_list_projection::{editor_status, editor_preview}`（`rules-list-status` / 非空时出现的 `rules-list-preview`），审阅条渲染 `rules-list-stage-toggle`、`rules-list-commit`（失败后标签切换为 Retry）与 `rules-list-discard`。提交经 `RuleListEditor::begin` 产出 source-fenced `CommitRuleList`，结果与 owner 读回经 `finish`/`observe_page` 收敛；丢弃调用 `discard` 零写；陈旧来源禁用提交/暂存并只允许显式丢弃后重绑。`pages/rules_rows.rs` 的 `rule_rows_for` 在 `editor.base` 存在时用共享 `draft_page(applied, editor)` 投影行，`Row::Rule` 携带 `edit_id: Option<RuleRowId>`；行启用/移动按钮在行带暂存身份时编辑共享草稿，无 owner 文档时保留既有直接 `ToggleRuleEnabled`/`MoveRule` 意图（既有 `rules_search` fixture 覆盖）。共享演示夹具 `infiltrator-composition::capture_fixtures::demo_pages::rules_page()` 补充 `RuleDocumentSnapshot`（profile-1、三条规则与目标）供 capture 真实投影草稿。
- **场景与注册表**：`tests/rules_list_editor.rs` 7 条挂载测试覆盖 success（暂存整表提交并读回收敛）、cancel（丢弃零写）、error（owner 拒绝保留草稿并显示共享状态句）、retry（同一草稿重试成功）、refresh（owner 刷新命中数读回零写）、stale（来源变化后提交/暂存禁用，显式丢弃重绑当前来源）、focus（切换 Providers/List 页签后草稿保持）。`capture/scenario.rs` 为 `RulesListEditor` 接入显式计划（`RULES_LIST_EDITOR_STAGE` 按压 `rules-list-stage-toggle`，锚定 `rules-list-preview`）及单测。`feature_evidence.tsv` 将 rules-list-editor NSH scenario `pending→anchored`（全量 anchors 230→231、NSH 场景 51→52）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 51→52/60、总 implemented 110→111、pending 10→9）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test rules_list_editor --test rules_list_commit_intent --test rules_search --test rules_highlight --test rules_geo_upgrade_intent --test rules_override_editor --test rules_provider_refresh --test rules_tracer_drawer`：**194/194 通过、0 跳过**（`2f3cbc68-311d-406d-a9a1-68414bf9ebc0`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`686e833e-c188-4acf-a1cf-f5bb904b3b92`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**7/7 通过**（`4682c9a0-de24-4b0f-9f73-82c8c10a1d64`，含新增 rules-list-editor 计划单测）。
  - 隔离诊断捕获 `rules-list-editor-standard,rules-list-editor-compact` 两条均 pass（`.evidence/captures/nsh/20261221T223845Z_31b428c7d6ad_dirty_1167291`，standard anchor `269,370,882,20`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'rules-list-editor' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空；standard bounds `269,370,882,20` / changed pixels `3814`，compact bounds `93,370,598,20` / `3814`，noise pixels 均 0。运行目录 `.evidence/runs/20261221T224018Z_1174766`，捕获目录 `.evidence/captures/nsh/20261221T224341Z_31b428c7d6ad_dirty_1195528`，源码指纹 `3ef501ce506804d7d9864d51b23f23a736da366481659350345da87066a33043`，构建 `628e1d69092d4c16ead66d5a546c7caddc5b1b00ecef154b75efa959194ce706`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `rules-list-editor` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享 `RuleListEditor`/`rule_list_projection` 与演示夹具文档，未做本轮 Slint 像素验收；列表编辑只提交 source-fenced typed owner 意图并消费读回，不代表真实规则内核持久化、真机、其他平台或发布认证。

## 续轮：NSH Editor YAML 校验错误导航（b439）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/editor_inspection.rs` 并从 `pages/editor_buffer.rs` 的 Document 面板挂载。状态行与每条诊断句直接消费共享 `infiltrator_presentation::profile_editor_projection::{document_inspection, document_diagnostic}`（`editor-inspection` / `editor-inspection-status`）；仅当 owner 发布 `DocumentInspection::Inspected(DocumentValidation::Invalid { diagnostics })` 时渲染可点击诊断列表 `editor-diagnostic-{index}`，同一批诊断同步映射为 `nsh_base::Editor` 的 `EditorDiagnostic` 标记（零基行/列定位到单字符区间）。`Buffer` 持有 `ComponentRef<Editor>` 并挂到 `nsh_base::editor()`，Document 目标绑定 `.diagnostics(...)`、Mixin 目标不显示文档校验面板；诊断按压经 `EditorApi::{go_to_line, set_selections, focus}` 先把光标移到 owner 报告的行列再聚焦并滚动到视口中央，不修改草稿、不提交写意图。校验事实只来自 owner `ProfileDocumentSnapshot.inspection`，UI 不自行解析 YAML 或推导校验结果。共享演示夹具 `infiltrator-composition::capture_fixtures::demo::profile_editor()` 发布 2000 行文档、`ProfileWriteProtection::Editable` 与第 1500 行（零基）第 0 列的 `DocumentInspection::Inspected(DocumentValidation::Invalid)` 诊断，`demo_baseline.rs` 挂入 `snapshot.profile_editor`。
- **场景与注册表**：`tests/editor_yaml_error_navigation.rs` 2 条挂载测试覆盖 success（合法文档显示共享 "Document valid" 状态、无诊断按钮、编辑器完整呈现文档且零写）与 error（非法文档列出两条 owner 诊断并显示共享 "Line {line} : Col {column} · {reason}" 句子，按压远处诊断后编辑器滚动到目标行且文档内容不变、仅允许 Profiles 编辑入口的 `LoadProfileDocument` 读取、零写）。`capture/scenario.rs` 为 `EditorYamlErrorNavigation` 接入显式计划（`EDITOR_YAML_ERROR_JUMP` 按压 `editor-diagnostic-0`，锚定 `editor-buffer-panel`）及单测 `editor_yaml_error_plan_jumps_to_the_first_diagnostic`。`feature_evidence.tsv` 将 editor-yaml-error-navigation NSH scenario `pending→anchored`（全量 anchors 231→232、NSH 场景 52→53）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 52→53/60、总 implemented 111→112、pending 9→8）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test editor_yaml_error_navigation --test editor_large_document --test editor_draft_navigation`：**196/196 通过、0 跳过**（`8570a9b2-ed00-4ea8-b0ef-f9d85b5b4a73`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`e749a9d3-036e-4e9d-9a7e-b71b3ee6c2a8`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**8/8 通过**（`fdbb2026-cded-4792-bb2d-605869dcf47a`，含新增 editor-yaml-error-navigation 计划单测）。
  - 隔离诊断捕获 `editor-yaml-error-navigation-standard,editor-yaml-error-navigation-compact` 两条均 pass（`.evidence/captures/nsh/20261221T231945Z_e789ef353cbd_dirty_1339825`，standard anchor `256,272,908,467`，compact anchor `80,280,624,199`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'editor-yaml-error-navigation' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空；standard bounds `256,272,908,467` / changed pixels `13473`，compact bounds `80,280,624,199` / `63407`，noise pixels 均 0。运行目录 `.evidence/runs/20261221T232638Z_1361174`，捕获目录 `.evidence/captures/nsh/20261221T233138Z_e789ef353cbd_dirty_1384562`，源码指纹 `cd1f49e62c6a27188fe38e37585276a5f1e5a8d17b233faa2a8699cd623ddb11`，构建 `8fe0f56fa654333f90afa60983a17a297cf1e165881ff543e741fd7bd3a99c6c`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `editor-yaml-error-navigation` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享 `profile_editor_projection` 与演示夹具文档，未做本轮 Slint 像素验收；校验与诊断来自 owner `ProfileDocumentSnapshot.inspection` 读回，错误跳转只定位编辑器光标/视口而不改文档，不代表真实 YAML 解析器持久化、Core 写入、真机、其他平台或发布认证。

## 续轮：NSH Editor 共享 YAML 片段光标插入（b440）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/editor_snippets.rs` 并从 `pages/editor_buffer.rs` 的 Document 面板挂载（位于保护信息与校验面板之间）。按共享 `infiltrator_contract::yaml_snippets::YAML_SNIPPETS` 渲染 `yaml_snippets_title` 与 `editor-snippet-{id}` 按钮（文案取共享 `label_key`）；按压时读取真实 `nsh_base::Editor` 主光标（`EditorApi::selections()`，UTF-16 列）和当前草稿，把零基行/UTF-16 列换算为 codec 的一基行/字符列，经 `NshHost::insert_profile_snippet` 提交 typed `ProfileSnippetRequest`。`store::insert_profile_snippet` 只调用已安装 host，不刷新快照、不写存储。`NshHost::insert_profile_snippet` 默认按 typed `Unsupported` 关闭；`DesktopNshHost` 经 session binding 调 `CoreApplication::insert_profile_snippet`（纯编解码路径）；`CaptureHost` 校验文档身份后调用 composition 夹具中基于真实 Mihomo codec 的 `insert_profile_snippet`。UI 用显式 `SnippetPhase::{Idle,Pending,Inserted,Rejected,Failed}` 表达本地请求阶段，业务结果只来自 owner 的 `ProfileDocumentSnippetOutcome`：`Inserted` 把 owner 内容与 `cursor_line`/`cursor_column` 应用到草稿并把编辑器选区/焦点放到 owner 报告的光标（列经共享 `utf16_offset_of_column` 换算），不提交 Core 写意图；`Rejected` 保持草稿不变并以共享 `profile_editor_projection::document_inspection` 在 `editor-snippet-status` 显示 owner 校验诊断；`Failed` 显示 owner 失败消息。共享 `infiltrator_contract::yaml_snippets` 新增 `utf16_offset_of_column`/`column_of_utf16_offset` 及 emoji 代理对夹取单测。`Buffer` 新增 `snippet_phase`/`snippet_target`/`can_insert_snippet`/`apply_snippet_insertion`，owner 源更新时复位阶段；`infiltrator-nsh` 新增 `infiltrator-test-support` dev 依赖供挂载测试复用真实 codec 夹具（`Cargo.lock` 同步 1 行）。
- **场景与注册表**：`tests/editor_snippet_insertion.rs` 2 条挂载测试覆盖 success（光标移到文档末尾后按 `editor-snippet-rule-geoip`，断言 owner 收到 `line=3,column=0` 的一基位置与片段 id、草稿变为预期拼接内容、后续输入落在 owner 报告的光标、零 Core 写）与 error（光标置于 `mode: rule` 第 1 行第 6 列后按 `editor-snippet-select`，断言 owner 返回 `Rejected`、`editor-snippet-status` 显示共享投影诊断句、草稿保持原样、零 Core 写）。`capture/scenario.rs` 为 `EditorSnippetInsertion` 接入显式计划（`EDITOR_SNIPPET_INSERT` 按压 `editor-snippet-ss`，结果 `Changed { anchor: "editor-buffer-panel" }`）及单测。`feature_evidence.tsv` 将 editor-snippet-insertion NSH scenario `pending→anchored`（全量 anchors 232→233、NSH 场景 53→54）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 53→54/60、总 implemented 112→113、pending 8→7）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-contract --lib yaml_snippets`：**4/4 通过**（`5dcf4618-d16c-4f9a-8a2a-7d07d75cc13a`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test editor_snippet_insertion --test editor_yaml_error_navigation --test editor_large_document --test editor_draft_navigation`：**198/198 通过、0 跳过**（`860f6f72-2866-4d77-834f-fa4ed3499fd2`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`e3fcb992-4714-4d92-a699-2a657e91020d`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**9/9 通过**（`a61ea3b4-e61c-47a2-913c-96d5a27ffee8`，含新增 editor-snippet-insertion 计划单测）。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过（含 `desktop-backend` 二进制宿主 `DesktopNshHost` 实现）。
  - 隔离诊断捕获 `editor-snippet-insertion-standard,editor-snippet-insertion-compact` 两条均 pass（`.evidence/captures/nsh/20261222T001647Z_44eb2e99db95_dirty_1593768`，standard anchor `256,272,908,507`，compact anchor `80,316,624,163`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'editor-snippet-insertion' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空；standard bounds `256,272,908,507` / changed pixels `2409`，compact bounds `80,316,624,163` / `3032`，noise pixels 均 0。运行目录 `.evidence/runs/20261222T002123Z_1613967`，捕获目录 `.evidence/captures/nsh/20261222T003002Z_44eb2e99db95_dirty_1750199`，源码指纹 `b8feb5c067c9c21abf91568ea7d24b1aa555d5f0c1ca648672cf6aa630f71ec4`，构建 `2bc89f75d3f8e173efff5ed8e4d62fb7ac3754a0f92535f6180ca5bca10d3ab9`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `editor-snippet-insertion` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享 `YAML_SNIPPETS` 目录与 `profile_editor_projection`，未做本轮 Slint 像素验收；片段拼接/校验来自 owner 配置的 codec 端口（Desktop 经 `CoreApplication::insert_profile_snippet`、捕获夹具经真实 Mihomo codec、Android 宿主无纯片段路径按 typed `Unsupported` 关闭），不代表真实文件持久化、Core 写入、移动端/其他平台或发布认证。本轮在 Editor Document 面板顶部新增片段栏改变此前 editor 业务的历史布局，之前批次像素回执保留为历史记录、不代表当前树全量复验。

## 续轮：NSH Rules 本地追踪统计检查器（b441）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/rules_statistics.rs` 并从 `pages/rules.rs` 的 List 页签挂载（位于列表编辑器/新增规则表单之后、规则行之前），删除旧的独立 `reset_hits_button` 与 `reset_hits_intent`。审计、页签/分页、清理确认与重置读回全部归共享 `infiltrator_presentation::rule_statistics_workbench::RuleStatisticsWorkbench`，状态、指标、行、分页、按钮门控、确认句与反馈全部经共享 `rule_statistics_inspector_projection::project_inspector` 投影（`rules-stats-panel`/`-status`/`-feedback`/`-actions`/`-refresh`/`-inspect`/`-prepare`/`-reset`/`-summary`/`-source`/`-last-hit`/`-tabs`/`-tab-summary`/`-tab-top`/`-tab-inactive`/`-rows`/`-empty`/`-prev`/`-page`/`-next`/`-cleanup`/`-cleanup-preview`/`-confirmation-status`/`-cleanup-confirm`/`-cleanup-cancel`）。`pages/rules.rs` 在同一个 owner `observed_doc` effect 中驱动 `RuleListEditor::observe_page` 与 `RuleStatisticsWorkbench::observe`；清理确认只经共享 `confirm_cleanup` 修改同一份 `RuleListEditor` 草稿（零 owner 写），取消只回退确认态；重置经 `store::dispatch_output(ResetRuleHitCounters { expected_source })` 并以 `CommandOutput::into_statistics_reset` 取回 typed 回执，`finish_reset` 校验来源/修订后等待新观测；刷新按钮显式调用 `store::refresh()` 读取 owner。共享演示夹具 `infiltrator-composition::capture_fixtures::demo_pages::rules_page()` 发布与 `profile-1`/`demo-rules-document` 同源、revision 7 的 `RuleHitAuditSnapshot`（总命中 1661、两条 top hits、`MATCH,PROXIES` 零命中死规则、延迟 18.5µs、`can_clear=true`），并把 `MATCH,PROXIES` 行命中数与审计对齐为 0（`GEOIP,CN,DIRECT` 对齐 1509）。
- **场景与注册表**：`tests/rules_statistics_inspector.rs` 10 条挂载测试覆盖 unknown（未观测审计保持未观测、动作禁用且无确认面板）、success（共享指标/来源/最近命中/行/页签切换）、cancel（清理取消后草稿不变且零写）、error（重置拒绝显示共享失败句、值保留且可重试）、retry（同源重试清空并禁用重置）、refresh（暂停手动时钟后显式刷新仅触发一次 owner 读并渲染新修订）、stale（读失败保留旧值为失效并禁用确认/重置，来源变更后退回未观测且确认态提示陈旧直至取消）、pending（重置提交/等待读回阶段禁用动作，随后新观测完成重置）、locale（切到 zh-CN 后共享中文文案与键）、cleanup（审计→准备→确认在共享草稿中停用零命中行，零 owner 写）。`capture/scenario.rs` 为 `RulesStatisticsInspector` 接入显式计划（`RULES_STATS_INSPECT` 按压 `rules-stats-inspect`，结果 `Changed { anchor: "rules-stats-feedback" }`）及单测。`feature_evidence.tsv` 将 rules-statistics-inspector NSH scenario `pending→anchored`（全量 anchors 233→234、NSH 场景 54→55）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 54→55/60、总 implemented 113→114、pending 7→6）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib --test rules_statistics_inspector --test rules_list_editor --test rules_list_commit_intent --test rules_search --test rules_highlight --test rules_geo_upgrade_intent --test rules_override_editor --test rules_provider_refresh --test rules_tracer_drawer`：**203/203 通过、0 跳过**（`353f8bc6-04f3-44c5-b6c0-bd03ab08d72c`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`351e141f-2e25-4505-9f48-d8e4b35ff93c`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**10/10 通过**（`4f1d4627-55c9-4035-9eeb-9599cd53aad8`，含新增 rules-statistics-inspector 计划单测）。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过。
  - 隔离诊断捕获 `rules-statistics-inspector-standard,rules-statistics-inspector-compact` 两条均 pass（`.evidence/captures/nsh/20261222T005852Z_0ff2ff92f46d_dirty_1849421`，standard anchor `269,520,882,20`，compact anchor `93,296,598,20`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'rules-statistics-inspector' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling 空；standard bounds `269,520,882,20` / changed pixels `1813`，compact bounds `93,296,598,20` / `2282`，noise pixels 均 0。运行目录 `.evidence/runs/20261222T012331Z_1957215`，捕获目录 `.evidence/captures/nsh/20261222T012514Z_0ff2ff92f46d_dirty_1963802`，源码指纹 `ecb764861ddc8288be232c93636bec771e8e7e8669c283b6482e5d2ef78d4b7f`，构建 `90b4afac9f2e6881917eae28b2d5d1927edba3d443d772ce5f85dd9de5e8e466`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `rules-statistics-inspector` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享 `RuleStatisticsWorkbench`/`rule_statistics_inspector_projection` 与演示夹具审计，未做本轮 Slint 像素验收；统计、清理草稿与重置回执来自 owner 快照与 typed `ResetRuleHitCounters` 回执，捕获夹具对重置等写意图按 `Unsupported` 拒绝（场景计划只按压本地审计动作），不代表真实规则内核持久化、Core 写入、移动端/其他平台或发布认证。本轮在 Rules List 页新增统计检查器并移除旧独立重置按钮，改变此前 rules 业务的历史布局，之前批次像素回执保留为历史记录、不代表当前树全量复验。


## 续轮：NSH App Routing 策略编辑器 typed 规则草稿与 owner 反馈（b442）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/app_routing_policy.rs` 并从 `pages/app_routing.rs` 挂载，旧页内单测迁至 `pages/app_routing_tests.rs`。owner 发布的模式/逐应用规则仍来自 `SurfaceSnapshot` 与共享 `AppRoutingPageModel`/`routing_projection` 文案；本地只以显式 typed `RuleDraft::{Empty,Staged}`、`PolicyAction::{Mode,Rule,Refresh}`、`PolicyFeedback::{Observed,Pending,Updated,Refused,Discarded}` 与令牌 transition 表达规则草稿和单次操作阶段。模式按压经共享页面模型构造 typed `SetAppRoutingMode`；行内规则按压只暂存本地规则草稿（`routing-rule-draft`），Apply 才提交 typed `SetAppRule`（携带 owner app id），Cancel 丢弃草稿零写，成功清空草稿并显示本地化反馈，拒绝保留草稿并显示 owner 原因可重试。页头摘要卡新增 `routing-summary`、`routing-feedback` 与显式 `routing-refresh`（调用 `store::refresh()`）；`policy_refusal` 从 `PageData.status` 派生加载/失败/不支持原因并复用共享 `surface_loading`/`surface_read_failed`/`surface_host_unavailable` 文案，不支持时禁用策略写控件且不提交写。行/草稿/模式控件带确定性测试标识（`routing-mode-{all,proxy,bypass}`、`routing-rule-{app}-{proxy,direct,block}`、`routing-rule-apply`/`routing-rule-cancel`、`routing-remove-{app}`）。新增 7 个 `app_routing_policy_*` 共享文案键（zh/en 置于 `locales_table_surface_*.rs`），复用既有 `refresh`/`common_confirm`/`btn_cancel`/`surface_*` 键。
- **场景与注册表**：`tests/app_routing_policy_editor.rs` 5 条挂载测试覆盖 success（模式与规则 typed intents/渲染 Core scope 并随 owner 读回更新、草稿成功清空）、cancel（丢弃草稿且零写）、error（owner 拒绝保留草稿并显示失败，重试成功）、refresh（暂停手动时钟后显式刷新仅触发一次 owner 读并渲染新读回）、unsupported（宿主不支持原因可见、策略写控件缺失且零写，刷新可恢复）；`app_routing_policy.rs` 3 条单测覆盖 page status 拒绝、pending 防重入/令牌校验与失败保留草稿。`capture/scenario.rs` 为 `AppRoutingPolicyEditor` 接入显式计划（`APP_ROUTING_MODE_ALL` 按压 `routing-mode-all`，结果 `Changed { anchor: "routing-feedback" }`）及单测；`capture/fixture.rs` 的 `CaptureHost` 新增 `SetAppRoutingMode` 的渲染 scope 校验与 owner 读回写回（其余未声明写意图仍按 typed `Unsupported` 拒绝）。`feature_evidence.tsv` 将 app-routing-policy-editor NSH scenario `pending→anchored`（全量 anchors 234→235、NSH 场景 55→56）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 55→56/60、总 implemented 114→115、pending 6→5）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib pages::app_routing`：**8/8 通过、0 跳过**（`9189d814-925d-4582-90ae-914711abd980`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --test app_routing_policy_editor`：**5/5 通过**（`ccce2f51-de63-412d-8736-bb9c2f1434ec`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**3/3 通过**（`f30c27e0-f966-4873-a6ce-43132d5437b0`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**11/11 通过**（`83af1bf4-d448-48c6-9f96-c31145fff5c8`，含新增 app-routing-policy-editor 计划单测）。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'app-routing-policy-editor' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling/unverified 空，anchor_results infiltrator-application/nsh/presentation 均 ok；standard bounds `273,163,874,21` / changed pixels `1700`，compact bounds `97,163,590,21` / changed pixels `1700`，noise pixels 均 0。运行目录 `.evidence/runs/20261222T020032Z_2112463`，捕获目录 `.evidence/captures/nsh/20261222T020619Z_67137425bc0a_dirty_2136628`，源码指纹 `f8df8461ddc97a9d78d8f63b0f7d3d0593e208240e275a6db0cc5f33014ea390`，构建 `61f0ea377717b6fcdd1f996429e858cc18f45638cfe32d2ab3c46653d8ded71e`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `app-routing-policy-editor` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享既有 `AppRoutingPageModel`/路由文案表，未做本轮 Slint 像素验收；挂载测试中的 typed intents 与读回来自合成 owner，捕获夹具只对 `SetAppRoutingMode` 做读回写回并拒绝其余策略写意图、场景计划只按压模式按钮，不代表真实 Core 写入、移动端/其他平台、真机或发布认证。本轮在 App Routing 页头新增反馈/刷新与规则草稿栏改变该页此前布局，之前批次像素回执保留为历史记录、不代表当前树全量复验。


## 续轮：NSH Proxies 探测参数审阅与共享 typed 编辑器（b443）

- **事实面**：新增共享 `crates/infiltrator-nsh/src/pages/probe_settings.rs`（旧 `pages/settings_probe.rs` 升级迁移后删除），由 Settings 页（保持 `settings-runtime-probe-*` 标识）与 Proxies 页共同挂载。Applied 探测参数仍只来自 owner `SurfaceSnapshot.probe_settings`，共享 `RuntimeProbeSettingsEditor` 继续拥有草稿、校验、pending 与匹配读回围栏；NSH 本地仅以显式 typed `ProbePanel::{Closed,Open}`、`ProbeNotice::{Observed,Updated,Refreshed}` 与 `ProbeReview` transition 表达 Proxies 侧审阅披露和操作反馈。Proxies 页头新增 `proxies-probe-settings-open` 打开按钮，审阅卡 `proxies-probe-settings-editor` 在打开后渲染标题/说明/状态（`proxies-probe-settings-status`）、URL/超时输入（`proxies-probe-settings-url`/`-timeout`）、Apply（`proxies-probe-settings-apply`，pending/失败后标签切换为 `common_retry`）、Cancel（`proxies-probe-settings-cancel`，丢弃草稿并关闭审阅且零写）与 Refresh（`proxies-probe-settings-refresh`，调用 `store::refresh()`）；Apply 仅经 `store::dispatch_output(CommandIntent::SetRuntimeProbeSettings { settings })` 以渲染 Core scope 提交通知，成功后读取 owner 快照并 `observe` 读回，失败保留草稿并显示 `proxies_probe_settings_failed` 句，校验/不可用/pending 均从共享编辑器状态派生。新增 4 个 `proxies_probe_settings_*` 共享文案键（zh/en 置于 `locales_table_surface_*.rs`），复用 `proxy_probe_settings_*`/`refresh`/`btn_cancel`/`common_retry` 等既有键。
- **场景与注册表**：`crates/infiltrator-nsh/tests/proxies_probe_settings.rs` 5 条挂载测试覆盖 success（打开审阅、编辑 URL/超时、Apply 经渲染 Core scope 提交 typed `SetRuntimeProbeSettings`、消费 Unit 回执并随 owner 读回更新输入与状态）、cancel（Cancel 关闭审阅且零写，重新打开显示 owner 原 Applied 值而非草稿）、error（owner 拒绝显示 `proxies_probe_settings_failed`、保留草稿并启用 Retry）、retry（同一拒绝草稿重试成功并更新读回）、refresh（暂停手动时钟后显式刷新仅触发一次 owner 读并渲染新 URL/超时）；`probe_settings.rs` 2 条单测覆盖 `ProbeReview` typed 迁移与状态行在 observed/pending/refused/applied 间的投影。`capture/scenario.rs` 为 `ProxiesProbeSettings` 接入显式计划（`PROXIES_PROBE_SETTINGS_OPEN` 按压 `proxies-probe-settings-open`，结果 `Visible { anchor: "proxies-probe-settings-editor" }`）及单测；`capture/fixture.rs` 的 `CaptureHost` 新增 `SetRuntimeProbeSettings` 渲染 scope 校验与 Available 读回（`CommandOutput::Unit`）并更新未声明写拒绝文案；共享演示夹具 `infiltrator-composition::capture_fixtures::demo_baseline.rs` 发布默认 `RuntimeProbeSettingsState::Available` 供探测参数控件渲染，`capture_fixtures.rs` 增补对应单测。`feature_evidence.tsv` 将 proxies-probe-settings NSH scenario `pending→anchored`（全量 anchors 235→236、NSH 场景 56→57）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 56→57/60、总 implemented 115→116、pending 5→4）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib pages::probe_settings`：**2/2 通过、0 跳过**（`7d6b0d47-9a45-4167-8ccb-be43c21757ef`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --test proxies_probe_settings`：**5/5 通过**（`450af35d-8dd0-4db2-810e-9252acbcdf59`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --test runtime_probe_settings_intent`：**2/2 通过**（`49f0d863-70af-4802-a7e4-a0a27feba3a2`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --lib pages::proxies --test runtime_probe_settings_intent`：**38/38 通过**（`126cc995-e9bf-477c-b646-03411052281b`）。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**4/4 通过**（`8fd2b036-6d94-4224-9942-b3be70fe9642`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**12/12 通过**（`d08f7c6d-f4b8-4f5d-bb02-c3e9a40ea92e`，含新增 proxies-probe-settings 计划单测）。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过。
  - 隔离诊断捕获 `proxies-probe-settings-standard,proxies-probe-settings-compact` 两条均 pass（`.evidence/captures/nsh/20261222T023327Z_733dffc15294_dirty_2239536`，standard anchor `256,292,908,302`，compact anchor `80,365,624,114`）。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'proxies-probe-settings' --surfaces nsh --replicates 2
    ```
    **certified 2/2 cells（1/1 business/surface pair）**，6 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling/unverified 空，anchor_results infiltrator-application/core/nsh/presentation 均 ok；standard bounds `256,328,908,303` / changed pixels `162555`，compact bounds `80,437,624,42` / changed pixels `25734`，noise pixels 均 0。运行目录 `.evidence/runs/20261222T023709Z_2254601`，捕获目录 `.evidence/captures/nsh/20261222T024334Z_733dffc15294_dirty_2284768`，源码指纹 `650bba6e43295e57f39f340615bf09df8c4a0e9ccd9f2c6f816d444dacff3647`，构建 `0f25808a780414680f37e235ed0d86f08ee347b9eba6dc253eff122be1606a9d`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `proxies-probe-settings` NSH 双视口；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享既有 `RuntimeProbeSettingsEditor` 与 `proxies-probe-settings` 历史锚点，本轮未改 Slint 也未做本轮 Slint 像素验收；挂载测试的 typed intent/读回来自合成 owner，捕获夹具对 `SetRuntimeProbeSettings` 做渲染 scope 校验与 Available 写回并拒绝其余声明外写意图，场景计划只按压打开按钮，不代表真实 Core 参数持久化/探测、网络请求、移动端/其他平台、真机或发布认证。旧 `pages/settings_probe.rs` 迁入共享 `pages/probe_settings.rs` 后 Settings 也共享 Cancel/Refresh/状态反馈，Proxies 页头新增打开按钮与审阅卡、演示夹具新增默认可用探测参数，均改变相关页面/夹具布局，之前批次像素回执保留为历史记录、不代表当前树全量复验。

## 续轮：NSH Proxies 自建节点/分享链接预览 typed 对话框与曲线/排版视觉降噪（b444）

- **事实面**：新增 `crates/infiltrator-nsh/src/pages/proxies_protocol.rs` 与嵌套 `pages/proxies_protocol_dialogs.rs` 并从 `pages/proxies.rs` 挂载（`pages.rs` 注册模块）：owner 发布的 `ProtocolStudioSnapshot` 仍是草稿、报告与分享链接预览的唯一真源。本地只以显式 typed 状态表达对话框与操作阶段：`ProtocolDialog::{Closed,CustomNode,UriImport}`、`CustomNodeOp::{Prepare,Save}`、`CustomNodePhase::{Editing,Pending,Staged,Saved,Refused}`、`UriImportPhase::{Editing,Pending,Previewed,Refused}`；`CustomNodeForm`/`UriImportForm` 只以令牌化 transition 处理编辑、提交与拒绝，拒绝消息经 `redact_line` 脱敏。Prepare 提交渲染 Core scope 的 `CommandIntent::PrepareCustomNodeDraft`，Save 提交 `SaveCustomNodeDraft`，分享链接导入提交 `ImportCustomNodeUri`；仅在 owner 发布匹配读回（或拒绝终态）后收敛本地阶段，取消/丢弃只清空本地表单并关闭对话框且零写，拒绝保留字段/输入并支持重试。对话框视觉重构：固定宽度模态卡片含图标标题、字段标签位于输入上方（不再依赖 placeholder 猜字段）、语义状态横幅（圆点 + 语义色），owner 发布事实后才出现草稿摘要/报告徽章/预览子卡（没有读回时不再堆叠四行空占位句）。图表与排版降噪：`components/ui_widgets.rs` 的 `sparkline_area` 改为单调三次 Hermite-Bézier 平滑曲线（Fritsch-Carlson 切线限幅、无过冲、非有限值归零、`shape-rendering="geometricPrecision"`），新增双序列 `sparkline_dual_area`；`pages/traffic.rs` 把实时波形从柱形条改为双序列平滑面积图卡片 + 图例胶囊，历史行改为 `row_card` 圆角轨道卡，实时头部改为上传/下载 rate card 与 freshness 状态徽章（仍消费共享 `project_traffic_readout`）；`pages/overview_cards.rs` 的运行概况移除 `Memory=… · CPU=… · limit=… · GC=…` 串联文字行，改为本地化 GC 状态胶囊，文案格式化由 `infiltrator-presentation::settings_status_projection::format_core_gc_status` 唯一拥有。新增 `proxies_protocol_*`（10 键）与 `overview_gc` 共享文案键（zh/en 置于 `locales_table_surface_*.rs`）。`capture/scenario.rs` 为两项业务接入显式计划（按压 `proxies-custom-node-open`/`proxies-uri-import-open`，分别锚定 `proxies-custom-node-modal`/`proxies-uri-import-modal`）及单测；共享演示夹具 `infiltrator-composition::capture_fixtures::demo_baseline.rs` 发布 `PageData::ready(ProtocolStudioSnapshot::default())`。
- **场景与注册表**：新增 `crates/infiltrator-nsh/tests/proxies_custom_node_modal.rs` 3 条挂载测试覆盖 success（打开对话框填字段、Prepare 经渲染 Core scope 提交并显示 owner 草稿/预览读回、Save 提交并读回保存结果）、cancel（取消零写、重开字段复位）与 error（拒绝保留字段并显示原因、Retry 成功）；新增 `crates/infiltrator-nsh/tests/proxies_uri_import_preview.rs` 3 条挂载测试覆盖 success（导入经渲染 Core scope 提交并显示 owner 预览/草稿/报告）、cancel（取消零写、重开清空输入）与 error（拒绝保留 URI 并重试成功）；`proxies_protocol.rs` 2 条单测覆盖 Prepare/Save/URI 状态迁移与状态文案。`feature_evidence.tsv` 将两项 NSH scenario `pending→anchored`（全量 anchors 236→238、NSH 场景 57→59、Slint 保持 59/60）；`cross_surface_manifest.tsv` 同步 NSH `pending→implemented`（NSH implemented 57→59/60、总 implemented 116→118、pending 4→2，正式 ready 保持 0/120）。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast -E 'test(pages::traffic::tests) | test(pages::overview::cards::tests) | test(components::ui_widgets::tests) | test(pages::proxies_protocol::tests)'`：**13/13 通过、0 跳过**（`91a0bbb1-e0b1-46fc-8331-924d6c7af637`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --build-jobs 2 --test-threads 2 --no-fail-fast --test proxies_custom_node_modal --test proxies_uri_import_preview --test traffic_clear_scope --test pilot_home --test runtime_telemetry_observation`：**15/15 通过、0 跳过**（`c8242721-c13e-4d74-af99-c2b65136365d`）。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过。
  - `cargo nextest run --locked --offline -p infiltrator-composition --features capture-fixtures --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture_fixtures::tests`：**5/5 通过**（`d282e521-75b3-45d0-b70d-93a873dd50db`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features capture-tools,desktop-backend --build-jobs 2 --test-threads 2 --no-fail-fast --lib capture::scenario`：**13/13 通过**（`bf61eedd-4e41-4d5d-a3e1-39cfad9ee117`，含新增两项对话框打开计划单测）。
  - 隔离诊断捕获 `proxies-custom-node-modal-standard,proxies-custom-node-modal-compact,proxies-uri-import-preview-standard,proxies-uri-import-preview-compact,overview-dark` 5 条均 pass（`.evidence/captures/nsh/20261222T051101Z_dfe0a7466598_dirty_3096716`）；`traffic-dark` 单条诊断 pass（`.evidence/captures/nsh/20261222T051436Z_dfe0a7466598_dirty_3127654`，临时路由矩阵），仅用于人工检查对话框、Overview/Traffic 视觉降噪与曲线效果。
  - 官方验收：
    ```sh
    bash scripts/parity/accept-surface-interactions.sh \
      'proxies-custom-node-modal,proxies-uri-import-preview' --surfaces nsh --replicates 2
    ```
    **certified 4/4 cells（2/2 business/surface pairs）**，8 场景捕获全部成功、0 失败，receipt 与 receipt-verification failures 均为 0，`source_coherence=[]`，`acceptance.json status=pass`、invalid/dangling/unverified 空，anchor_results infiltrator-application/nsh/presentation 均 ok；`proxies-custom-node-modal` standard bounds `1,1,1178,778` / changed pixels `151788`、compact bounds `1,1,718,478` / changed pixels `124630`；`proxies-uri-import-preview` standard bounds `1,1,1178,778` / changed pixels `156464`、compact bounds `1,1,718,478` / changed pixels `96186`；noise_pixels 均 0。运行目录 `.evidence/runs/20261222T053637Z_3288444`，捕获目录 `.evidence/captures/nsh/20261222T054730Z_dfe0a7466598_dirty_3353882`，源码指纹 `ea62c6eac8ae2fba23c6fca520efdd01a36fe7eb46189f7ee606c35752dd58d0`，构建 `2afc691059c14adbb4d15ffac2e31cf512d5c5b3442b5ebdc722803ad4a39136`。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/closure/doc-governance/mod-rs/todo-governance/todo-status/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本次认证只覆盖 Linux x86_64 隔离 KWin+niri 栈上的 `proxies-custom-node-modal` 与 `proxies-uri-import-preview` NSH 双视口；`overview-dark`/`traffic-dark` 的隔离诊断捕获只用于人工查看视觉降噪与曲线效果，不替代官方验收回执或正式 corpus；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`cross_surface_manifest.tsv` 保持 `implemented` 而非 `ready`（正式 `ready=0/120`），`shell-keyboard-focus` 仍无独立可渲染 carrier。Slint 仅共享合同/文案表与历史锚点，本轮未做 Slint 像素验收；挂载测试的 typed intent/读回来自合成 owner，捕获夹具只发布默认 ready 的 `ProtocolStudioSnapshot`，场景计划只打开对话框，不代表真实 Core 节点写入/URI 解码、移动端/其他平台、真机或发布认证。本轮改变 Proxies 页头按钮/对话框、Traffic 页与 Overview 卡片布局及图表曲线算法，之前批次像素回执保留为历史记录、不代表当前树全量复验。

## 续轮：NSH 跨页视觉系统化与文字倾泻降级（b445）

- **事实面**：新增两个共享视觉原语（`crates/infiltrator-nsh/src/components/ui_widgets.rs`）：`action_label` 以 canonical Lucide 图标与文字标签同行同色，文字节点仍是按钮的可访问名，故 `role:button[…]` 与 `>> text:…` 断言不变；`metric_card` 以语义 tint/border 呈现「图标 + caption 标签 + `NumericDense` 大号数值」的指标块。逐页接入：`pages/rules_statistics.rs` 面板头改为图标块 + 标题 + 状态副行，四个动作用图标按钮，四个统计指标由裸文字行改为指标卡，来源/最近命中改为图标 caption 行，页签图标化，统计行由单行拼接改为结构化行卡（序号徽章 + 等宽规则 + 计数徽章 + detail 副行）；`pages/connections.rs` 头部两条拼接文字改为活动连接/上传/下载三张指标卡，暂停冻结态由 `FeedPhase::Paused { summary, traffic }` 改为 `FeedPhase::Paused { header: HeaderFacts }` 单一 typed 事实结构，新增 `pages/connections_header.rs` 承载 `HeaderFacts`/`header_facts`/`header_cards`，旧 `summary_line`/`traffic_line` 删除不留双轨；`pages/proxies_speedtest.rs` 阶段改 typed `phase_tone` 语义徽章（由 `SpeedtestPhase` 派生，不解析文案），开始探测改主色图标按钮，取消探测改图标按钮，并发数步进收进胶囊；`pages/proxies_row_actions.rs` 收藏/展开/测速药丸与组移动按钮图标化；`pages/proxies.rs` 全部测速与 `pages/proxies_protocol.rs` 两个协议入口按钮图标化；`pages/connections_close.rs` 单行断开与 `pages/connections_bulk_close.rs` 关闭全部连接图标化；`pages/logs.rs` 滚屏锁定/导出日志/清空日志与 `pages/logs_export.rs` 导出动作图标化。新增共享文案键 `connections_header_active`（zh/en 置于 `locales_table_surface_*.rs`）。本批只改表现层：typed intent、命令、读回、owner 事实与状态机全部未改。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test rules_statistics_inspector --test pilot_connections --test speedtest_progress_cancel_error --test speedtest_and_clear_active --test proxies_favorite_keyboard --test proxies_node_detail_drawer --test proxies_keyboard_readback --test proxies_order --test proxies_custom_node_modal --test proxies_uri_import_preview`：**49/49 通过、0 跳过**（`12130afc-8dc1-4a6d-be0e-089d9d65d8f5`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast -E 'test(~logs)'`：**24/24 通过、0 跳过**（`4d8ecc60-7df7-4b6f-b9b8-5c38e2df8a20`）。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --lib --test-threads 2 --no-fail-fast -E 'test(~connections) or test(~speedtest) or test(~ui_widgets) or test(~protocol) or test(~pause_freezes) or test(~header)'`：**21/21 通过、0 跳过**（`b927f8b8-4877-4f42-81e3-47479c4172d6`）。
  - `cargo check --locked --offline -p infiltrator-nsh -p infiltrator-shared`：通过。
  - 隔离诊断捕获 `rules-dark,connections-dark,proxies-dark,proxies-custom-node-modal-standard` 4 条均 pass（`.evidence/captures/nsh/20261222T071024Z_7b9f432961ec_dirty_43729`）；`logs-dark` 单条诊断 pass（`.evidence/captures/nsh/20261222T075944Z_7b9f432961ec_dirty_642146`）。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本批**未跑官方 `accept-surface-interactions.sh` 像素验收**，只有隔离诊断捕获供人工查看改版效果，因此本批不新增任何像素回执，manifest 保持 `implemented` 而非 `ready`（正式 `ready=0/120`）；被改版的 rules/connections/proxies/logs 页既有的历史像素回执只代表对应批次源码，不代表当前树复验；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`shell-keyboard-focus` 仍无独立可渲染 carrier；Slint 未做任何像素验收；本批不动业务语义，typed intent、命令、读回与 owner 事实全部未改，挂载测试的 owner 仍是合成 owner，不代表真实 Core 行为、移动端/其他平台、真机或发布认证。

## 续轮：NSH Profiles/Runtime/Overview/DNS 视觉对标 FlClash（b446）

- **事实面**：对标仓库内已登记的 FlClash 桌面参照（`docs/reference/flclash-desktop/`）与其上游 `lib/views/dashboard/widgets/card.dart`、`traffic.dart`、`style.dart` 的实际做法（卡片头「弱化图标 + 标题」、`DashboardChip` 语义芯片、**所有数字用 tabular 等宽字形**、弱化标题色、图表两级系列色），据此继续降级 NSH 的文字倾泻：`components/ui_widgets.rs` 新增 `numeric_action_label`（图标 + **等宽**数字标签），`metric_card` 的数值改为 `tabular_nums()`；`pages/profiles.rs` 的共享 `action()` 改为接收 `IconSemantic`，Profiles 顶栏、行内动作与 Editor 侧动作按钮全部图标化（文字节点仍是可访问名，按文案按压的既有测试不受影响）；`pages/profile_row.rs` 把 `Row.detail` 拼接串拆成 typed 的 `traffic`/`updated`/`schedule`，行内流量事实改为三个独立等宽 chip，共享 `traffic_caption` 删除；`pages/overview.rs` 的 `rates_line` 删除与流量子卡重复的上传/下载速率（同一事实只留一处），新增 `traffic_labels()` 统一从共享 owner 解析三个标签，子卡速率新增 `overview-traffic-{up,down}-rate` 锚点；`pages/overview_dashboard.rs` 的「峰值 · 累计」拆为两条独立弱化标签行；`pages/overview_cards.rs` 卡片标题弱化、上移/下移改图标；`pages/runtime.rs` 的资源行与离线启动行改为 typed `Row::Resources`/`Row::Offline` + 指标卡（共享层新增 `project_core_resources`/`project_offline_startup`，旧的 `format_core_resources`/`format_offline_startup` 与 `core_resources_status`/`core_offline_status` 文案键一并删除）；`pages/dns.rs`/`dns_editors.rs`/`dns_panels.rs` 按钮图标化，DNS 泄漏观测由 `LeakDisplay::listing()` 拼接串改为直接渲染共享 typed `LeakRow`（`listing()` 删除）。新增文案键 12 个（zh/en 置于 `locales_table_surface_*.rs`）。本批只改表现层与共享投影，不新增业务事实、不改任何 typed intent、命令、读回或状态机。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test profiles_catalog --test profile_aggregator_wizard_confirm --test profile_filter_editor_confirm --test profile_import_accessibility --test profile_overrides_intent --test profile_subscription_filter_owner --test profile_subscription_refresh --test profile_subscription_settings --test flows --test editor_draft_navigation --test editor_large_document --test editor_snippet_insertion --test editor_yaml_error_navigation --test profiles_diff_viewer --test profiles_script_export_review --test profiles_script_sandbox --test profiles_snapshot_restore_confirm --test overview_probe_intent --test overview_topology_drilldown`：**93/93 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test dns_fake_ip_flush_confirm --test dns_hosts_editor --test dns_leak_alert --test dns_settings_observation --test runtime_probe_settings_intent --test runtime_telemetry_observation --test pilot_home --test overview_watchdog --test overview_card_reorder --test overview_layout_intent --test profiles_catalog --test flows --test rules_statistics_inspector`：**75/75 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --lib --test-threads 2 --no-fail-fast -E 'test(~runtime) or test(~profiles) or test(~dns) or test(~overview) or test(~settings_status)'`：**38/38 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-presentation --lib --test-threads 2 --no-fail-fast -E 'test(~dns_leak) or test(~settings_status)'`：**4/4 通过、0 跳过**。
  - `cargo check --locked --offline -p infiltrator-nsh -p infiltrator-presentation -p infiltrator-shared`：通过。
  - 隔离诊断捕获 `overview-dark,profiles-dark,connections-dark,runtime-dark,dns-dark` 5 条均 pass（`.evidence/captures/nsh/20261222T105708Z_9804105ecaed_dirty_900750`）。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本批**未跑官方 `accept-surface-interactions.sh` 像素验收**，只有隔离诊断捕获供人工查看改版效果，因此本批不新增任何像素回执，manifest 保持 `implemented` 而非 `ready`（正式 `ready=0/120`）；被改版的 profiles/runtime/overview/dns 页既有的历史像素回执只代表对应批次源码，不代表当前树复验；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`shell-keyboard-focus` 仍无独立可渲染 carrier；Slint 未做任何像素验收，本批的共享 presentation 投影变更只影响 NSH 消费侧，Slint 仍走其既有路径；挂载测试的 owner 仍是合成 owner，不代表真实 Core 行为、移动端/其他平台、真机或发布认证；「对标 FlClash」只取其卡片层级与排版做法，未复制其 Flutter 代码或引入第二套设计资源身份。

## 续轮：NSH 版面密度与空间利用率（b447）

- **事实面**：按 [空间利用率强制标准](SPACE_UTILIZATION_STANDARD.md) 的收口顺序（填满 → 合并同族区块 → 提升密度并只读 `LumenTheme` 令牌）重排 NSH 四页版面：Runtime 的「内核状态 / 内核版本通道」两条全宽单行卡合并为 typed `Row::Facts` 网格（`Fact { label, detail }`，连续事实并入同一网格，段落与指标块另起网格），「内核资源」四卡与「离线启动」六卡改用 CSS Grid 排成整齐网格（原先 5+1 错位折行），生命周期行与版本动作同行；测速卡的「结果透视 / 历史探测记录」加图标；DNS 的「清空缓存 / 查询记录」由竖排两行改同行，Hosts 摘要与「编辑 Hosts 映射」按钮同行，泄漏卡的「发起交叉探测」按钮移到卡头标题行右侧（标题弱化、动作归位），核心开关行改为带卡面与描边的紧凑行；Overview 的「运行概况」卡把内存/CPU 由上下堆叠改为两列网格并给数值加 `tabular_nums()`；Profiles 行内动作条改用共享 `compact_action`（更小字号与内边距），「订阅过滤」补图标，自建节点表单补区块标题与图标按钮。全部图标取自既有 `IconSemantic` 闭集，本批未新增任何文案键（自建节点标题复用既有 `profiles_custom_node_toggle`）。本批只改表现层与排布，不新增业务事实、不改任何 typed intent、命令、读回或状态机。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test dns_leak_alert --test dns_hosts_editor --test dns_settings_observation --test dns_fake_ip_flush_confirm --test runtime_telemetry_observation --test runtime_probe_settings_intent --test pilot_home --test overview_watchdog --test overview_card_reorder --test overview_layout_intent --test profiles_catalog --test flows --test rules_statistics_inspector`：**75/75 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test profiles_catalog --test flows --test profile_subscription_filter_owner --test profile_import_accessibility --test profile_overrides_intent --test profile_aggregator_wizard_confirm --test profile_filter_editor_confirm --test profile_subscription_refresh --test profile_subscription_settings --test dns_leak_alert --test dns_hosts_editor --test runtime_telemetry_observation --test pilot_home --test overview_card_reorder`：**68/68 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --lib --test-threads 2 --no-fail-fast -E 'test(~runtime) or test(~dns)'`：**14/14 通过、0 跳过**。
  - `cargo check --locked --offline -p infiltrator-nsh`：通过。
  - 隔离诊断捕获 `overview-dark,profiles-dark,dns-dark,runtime-dark` 4 条均 pass（`.evidence/captures/nsh/20261222T135928Z_e45d7fb0a72a_dirty_2572779`）。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本批**未跑官方 `accept-surface-interactions.sh` 像素验收**，只有隔离诊断捕获供人工查看改版效果，因此本批不新增任何像素回执，manifest 保持 `implemented` 而非 `ready`（正式 `ready=0/120`）；`scripts/parity/space_utilization.py --surface nsh --current` 因 NSH 帧未发布 `CAPTURE_CHROME` 几何回执而只报「chrome: 0/4 frames published their own geometry」，**本批的利用率改版尚无判定器判决**，只能由人工截图复核，空间利用率的合规结论保持「部分」；被改版页面的历史像素回执只代表对应批次源码；全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布，`shell-keyboard-focus` 仍无独立可渲染 carrier；Slint 未做任何像素验收，本批改动全在 NSH 表面内；挂载测试的 owner 仍是合成 owner，不代表真实 Core 行为、移动端/其他平台、真机或发布认证。

## 续轮：NSH 空间利用率判定接入与侧栏折叠控件（b448）

- **事实面**：本批把「利用率只能靠肉眼判断」的缺口补成硬判决，并继续降低文字堆砌。**判定接入**：新增 `crates/infiltrator-nsh/src/capture/chrome.rs`，捕获宿主从活的 GTK 部件树实测本帧外壳几何（导航列宽、导航栈末行底边、带标签列的首字形 leading、页身内边距、页身上下留白、底部带、折叠控件带），写入契约的 `CAPTURE_CHROME` 行（词汇用共享 `ShellChromeFacts::to_marker_line`）；`capture/gtk.rs` 拆出 `capture/render.rs` 守住 800 行预算；侧栏新增稳定部件名 `shell-sidebar-column`/`shell-dock-band`/`shell-sidebar-toggle` 供测量。**侧栏折叠控件**：新增「收起/展开」按钮（`ChevronLeft`/`ChevronRight`），走既有 typed 意图 `CommandIntent::ApplySidebarExpansion { intent: Toggle }`，可用性由 `SidebarExpansionCapability::can_expand()` 决定；导航选中指示条改为绝对定位，不再占横向空间，所有导航行图标统一从列左缘起算。**页面去文字堆叠**：`pages/connections.rs` 的 `Row::Connection` 把拼接串 `detail` 换成 typed `ConnectionFacts { chain, upload, download }`，行内改为三个独立图标 chip（链路 `Network` + `↑`/`↓` 等宽速率）；`pages/traffic.rs` 速率卡数值加等宽字形；`pages/proxies_list.rs` 节点卡去掉行间分隔线、延迟加等宽字形。**宿主帧卫生**：捕获窗口 `resizable=false`，niri 捕获配置加 `prefer-no-csd`，使合成器帧与产品自身渲染一致；判定器改为只在该表面被契约声明 primary-content 场景时才用该清单判决。本批只改表现层、排布与捕获/判决基础设施，不新增业务事实、不改任何 typed intent、命令、读回或状态机。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：
  - `cargo nextest run --locked --offline -p infiltrator-nsh --test-threads 2 --no-fail-fast --test dns_leak_alert --test dns_hosts_editor --test dns_settings_observation --test dns_fake_ip_flush_confirm --test runtime_telemetry_observation --test runtime_probe_settings_intent --test pilot_home --test overview_watchdog --test overview_card_reorder --test overview_layout_intent --test profiles_catalog --test flows --test rules_statistics_inspector --test pilot_connections`：**88/88 通过、0 跳过**。
  - `cargo nextest run --locked --offline -p infiltrator-nsh --lib --test-threads 2 --no-fail-fast -E 'test(~runtime) or test(~dns) or test(~connections) or test(~traffic) or test(~proxies) or test(~sidebar) or test(~shell) or test(~settings)'`：**105/105 通过、0 跳过**。
  - `cargo check --locked --offline -p infiltrator-nsh` 与 `--features capture-tools,desktop-backend`：通过。
  - `python3 scripts/parity/space_utilization.py --self-test`：**93/93 通过**。
  - 隔离诊断捕获 `overview-dark,profiles-dark,dns-dark,runtime-dark,connections-dark,proxies-dark` 6 条均 pass（`.evidence/captures/nsh/20261222T181709Z_752805333f90_dirty_508999`）；**空间利用率判定器对该批 6 帧 `--enforce` 判决 `violations=0`**（expanded 档 unused 中位 4.5%、最高 43.4%，在该页形态上限内；rail non-nav chrome 0.0%、nav void 4.0%、nav tail 预算用 82.0%，均未越线）。
  - 静态门：line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n 均 0 findings，`cargo fmt` 与 `git diff --check` 干净。
- **诚实边界**：本批**未跑官方 `accept-surface-interactions.sh` 像素验收**，隔离诊断捕获只供人工查看视觉效果，因此本批不新增任何像素回执，manifest 保持 `implemented` 而非 `ready`（正式 `ready=0/120`）；空间利用率的 0 violations 来自**单一批次 6 帧的诊断捕获**，不是全矩阵 60 项的发布语料，全量 `.evidence/corpora/0.81/nsh/manifest.tsv` 仍未发布；NSH 侧栏折叠控件经 typed 意图提交，但合成 owner 未验证该偏好的读回闭环；`primary_content` 契约仍未声明 NSH 场景，故 NSH 帧暂不参与该腿；挂载测试的 owner 仍是合成 owner，不代表真实 Core 行为、移动端/其他平台、真机或发布认证；Slint 未做任何像素验收。

## 续轮：NSH 表现层去文字堆叠与 nsh 0.11.0（b449）

- **事实面**：按三份顶级 UI 教学仓库（`Moddingflow/better-design`、`vercel-labs/web-interface-guidelines`、`narenkatakam/ux-audit`）提炼的判据逐页审稿，判据清单只作草稿留在 `.evidence/wip/nsh-ui-review-checklist.md` 并逐条映射回本仓真源（间距 `responsive_viewport`、色彩 `LumenTheme`、字级 `TextRole`、图标 `IconSemantic` 闭集、形态 `page_structure`、判决 `space_utilization.py`）。**去文字堆叠**：Logs 的日志列表收进填满页身的卡（发丝分隔平铺行，原 32.7% 尾空地）；Rules 的空摘要行不再渲染（原 5.0% 内部死带），规则行的 `hits`/`disabled` 拆成 typed 字段；Doctor 的检查行拆成 typed `Row { state: DoctorStatus, state_word, category, hint }` 并给状态词配 `ui::badge` 语义色（状态不只靠颜色）；Sync 的快照行把 `"{ts} · {device} · {size}"` 拆成三个独立字段；DNS、Connections（`ConnectionFacts` 拆到 `connections_facts.rs`）、App Routing、Profiles、Settings 同批去拼接串并把动作按钮图标化。**可访问名冲突（真实缺陷）**：侧栏折叠钮与内容区披露钮都渲染英文 "Collapse"，`text:Collapse` 命中两个可按视图，b448 之后 `proxies_group_expanded` 失败；改为侧栏专用词 `nav_sidebar_hide`/`nav_sidebar_show`（"隐藏导航"/"显示导航"），并从两张文案表删除已无消费者的 `nav_sidebar_toggle_collapse`/`nav_sidebar_toggle_expand`（全仓复查确认 Iced/Bevy 已退役、Slint/Android 从未使用）。**key 缺陷（真实回归）**：`Row::Facts`/`Resources`/`Offline` 的 key 只含 label，事实变了行不重绘（Runtime 版本号停在旧值）；改为 key 只表身份、内容包在 `dynamic(...)` 里响应式重读，Proxies 组展开按钮改为 `impl Fn() -> bool + Copy` 响应式读取，Profiles 行 key 保持纯身份（把事实塞进 key 会让打开的订阅设置表单被替换）。本批只改表现层与排布，不改任何 typed intent、命令、读回、owner 事实或状态机。
- **框架升级**：`nsh-core/base/engine/testing/macros/platform-{linux,macos,windows,android,apple}` 由 `=0.10.1` 升到上游 2026-12-23 发布的 `=0.11.0`（`Cargo.lock` 同时把 `taffy` 0.16.1 → 0.17.0）；`cargo check -p infiltrator-nsh --tests` 零错误（源码兼容），Android 宿主的 `nsh_android::main!` 与 `Root::of::<App>()` 在 0.11.0 仍存在；依赖新鲜度台账与第三方许可声明同批更新（依赖新鲜度守卫 0 findings）。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：`cargo nextest run --locked -p infiltrator-nsh -p infiltrator-shared --build-jobs 2 --test-threads 2` **621/621 通过、0 跳过**（NSH 536 + shared 85）；`cargo check -p infiltrator-nsh --tests` 零错误；静态守卫 line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n/dependency-freshness/cargo-lock-sync 均 0 findings。
- **诚实边界**：本批**未跑官方 `accept-surface-interactions.sh` 像素验收**，诊断捕获只供人工查看，manifest 保持 `implemented` 而非 `ready`（正式 `ready=0/120`）；空间利用率对本轮受影响的 logs 场景已由诊断捕获 `20261224T094602Z_1bbf8aeb517e_dirty_2412085` 判决 **violations=0**（logs unused 3.1%，framed 上限 4%；10 场景批次早先的其余 9 帧仍以 `20261224T091917Z_1bbf8aeb517e_dirty_2282125` 记录，单批诊断不是全矩阵发布语料）；`primary_content` 契约仍未声明 NSH 场景；nsh 0.11.0 的平台宿主（macOS/Windows/Android）只做 API 静态核对，未在对应目标构建；挂载测试的 owner 仍是合成 owner，不代表真实 Core 行为、其他平台、真机或发布认证。

## 续轮：NSH 专属质量守卫与列表页结构 owner（b450）

- **事实面**：对照 Slint 已有的 22 条专属守卫，NSH 此前一条都没有，同类缺陷因此反复复发。本批新增七条 NSH 专属守卫（每条带 planted 正反例自测，删掉结构必须变红）：`nsh-list-page-guard.py`（NSH-013：列表页必须是 `CardHeight::PageBody` 的卡 + 共享 `list_body` 滚动，页身高度只由 shell 发布一次，禁止页面自己量窗口或量 bounds）、`nsh-key-freshness-guard.py`（NSH-022：行 key 只表身份，可变事实必须经响应式闭包或 `dynamic(...)` 重读）、`nsh-accessible-name-guard.py`（NSH-007：同一帧内两个不同动作不得共用同一可访问名，纯图标控件必须有名字）、`nsh-numeric-role-guard.py`（NSH-008：`.tabular_nums()` 必须通过 `TextRole` 取字号且角色属于契约的等宽数字族）、`nsh-meta-string-guard.py`（NSH-006：`·`/`|`/`, ` 拼接的多事实行必须拆成独立字段，诊断载荷按结构豁免）、`nsh-surface-ladder-guard.py`（NSH-021：表面阶梯逐皮肤单调、状态色不得与所在表面同色、NSH 不得另立第二套调色板）、`nsh-flag-shape-guard.py`（NSH-020：国旗 4:3 全出血直角，持旗容器声明任何圆角即违规，旗资产与目录必须一致）。同时新增共享结构 owner `components/page_body.rs`：typed `CardHeight { Content, PageBody }`（枚举而非 bool）、唯一发布页身可用高度的 `page_body_frame()`、唯一拥有卡内滚动的 `list_body()`；Logs/Rules/Connections 三页改为消费它，全部 test_id 与可访问名保持不变。七条守卫已接入 `scripts/quality/check-structure.sh`。
- **场景与注册表**：不新增业务锚点；`feature_evidence.tsv` anchors 238、NSH 场景 59/60，`cross_surface_manifest.tsv` total implemented 118/120、pending 2、正式 ready 0/120，均不变。
- **验证证据（L）**：七条守卫 `--mode enforce` 均 0 findings（list-page 0、key-freshness accepted=0、accessible-name accepted=8、numeric-role accepted=9、meta-string accepted=0、surface-ladder accepted=1、flag-shape 0），各 `--self-test` 与对应 unittest 文件全绿；静态门 line/import/stdout/typed-state/implicit-state/flag-plate/test-layout/parity-coverage/parity-reference/mod-rs/shared-copy/i18n/dependency-freshness/cargo-lock-sync 均 0 findings。
- **诚实边界**：守卫是静态源码判据，不是像素证据；meta-string 与 key-freshness 的棘轮债务已在本批清零（37→0、8→0），surface-ladder 仍留 1 条 Forest 极性待 ladder owner 裁决，accessible-name 仍留 8 条登记在案、只能减；`CardHeight::Content` 当前无消费者（带文档化 `#[allow(dead_code)]`）；可访问名守卫对「同一 key 被两个 builder 复用」的 6 处只能提示不能证明；本批**未跑官方像素验收**，manifest 保持 `implemented`；受影响 logs 诊断捕获已以 `space_utilization.py --surface nsh --current --enforce` 判决 violations=0。

## 续轮：NSH 官方双视口 acceptance 收口（b452）

- **事实面**：官方 acceptance 首轮发现 `dns-leak-alert` 与 `overview-reconnect-mask` 的 outcome anchor 在 route-only baseline 中没有真实变化；另发现 compact editor/Profiles baseline 两次捕获跨 locale，及 speedtest compact 在 reactive action 挂载窗口拒绝 press。修复均落在真实 owner/capture 语义：DNS route-only fixture 改为 owner 的「已配置、未探测」状态；Reconnect outcome 改锚定 `overview-lifecycle-readout`，恢复读回发布 `CoreLifecycle::Ready`；route-only capture 增加 12 个连续稳定帧等待 host hydration；`Action does not exist` 只作为控件动作表尚未挂载的 `Wait`，下一 settled frame 重新寻找同一生产控件，不放宽 pixel judge。
- **验证证据（L）**：官方 `python3 scripts/parity/accept_surface_interactions.py --surfaces nsh --all` **118/118 cells、59/59 business/surface pairs certified**，run `.evidence/runs/20261226T075857Z_3394217`，source coherence 通过；修复后的 targeted matrix 12/12 pass；受影响 NSH 测试 5/5 pass；compact editor route-only 两次 PNG SHA-256 相同；最终源码重新发布完整 corpus `.evidence/captures/nsh/20261226T081817Z_060514c94584_dirty_3475909`，`183/183` pass。
- **场景与注册表**：不新增业务锚点；仍为 anchors 238、NSH 59/60（59 个可渲染业务），总 manifest 118 implemented、2 pending、正式 ready 0/120。
- **诚实边界**：本地 NSH acceptance 只证明 Linux x86_64 隔离 KWin+niri 栈，不代表 Slint、Windows/macOS/Android/iOS、真机、CI、签名或发布；正式跨表面 ready 仍为 0/120，0.81 不建发布分支、不打标签、不发版。

## 续轮：NSH 剩余业务计划接线与 59 业务双视口全量捕获（b451）

- **事实面**：`CaptureScenario::plan()` 现对注册表的 59 个 NSH 业务全部返回 `ScenarioPlan`。本批为剩余 18 个业务补上真实 `Press`/`Type` 步骤、owner 预条件与读回答案，覆盖 Core 回滚/恢复、权限/端口修复、Reconnect mask、Overview 卡片重排、Proxies 分组/详情、Rules tracer/override/provider refresh/statistics、DNS leak、Connections grouping/search、Runtime telemetry、Shell routing、Sync restore 与 speedtest progress/cancel。捕获驱动按 settled frame 一步一停，以显式 `StepError::Wait`/`NeedsScroll` 区分等待与滚动；Page Down/Page Up 通过当前 Rules tab 实际挂载的 scroll viewport 路由，`Visible` anchor 才允许 reveal-scroll，`Changed` anchor 不因滚动伪造差异。Rules List/Providers/Tracer 三个滚动容器按实际挂载选择；Connections 搜索摘要、Rules tracer/override 控件、Linux Proxies 详情按钮补齐稳定身份；权限面板只在 owner 发布 revision 后挂载；Rules rows 移到 statistics panel 之前。`speedtest-progress-cancel` 的注册表 native route 修正为 `proxies`，共享形状仍为 `runtime_workbench`，生成器与 canonical matrix 已同步。
- **场景与注册表**：不新增业务锚点；仍为 anchors 238、NSH 59/60（59 个可渲染业务，`shell-keyboard-focus` 无独立 carrier）、total implemented 118/120、pending 2；`speedtest-progress-cancel` 的 contract route 与捕获矩阵已一致。
- **验证证据（L）**：完整 NSH capture run `.evidence/captures/nsh/20261226T031023Z_31cb7dd4743e_dirty_889019` **183/183 pass**（639s），发布 `.evidence/corpora/0.81/nsh/manifest.tsv`，其中 59 个业务的 standard/compact **118/118 cells pass**；`cargo nextest run --locked -p infiltrator-contract -p infiltrator-nsh -p infiltrator-shared --build-jobs 2 --test-threads 2` **1296/1296 通过、0 跳过**；NSH/contract/shared clippy `--all-targets -D warnings` clean；`generate_unified_matrix.py --check` 与 parity Python unittest **176/176 OK**；packaging unittest 因机器负载首次超时后独立复跑 **41/41 OK**。
- **诚实边界**：上述 183 帧是本机 NSH capture corpus 的真实像素回执，不等同于跨表面或平台完成；官方 `accept_surface_interactions.py --surfaces nsh --all` 已启动，run `20261226T041539Z_1415008` 尚未返回，故本批不把 formal acceptance、`ready` 或全平台接棒写成完成；Slint、Windows/macOS/Android/iOS、真机、CI 与发布签名仍按 0.81 外部门处理。
