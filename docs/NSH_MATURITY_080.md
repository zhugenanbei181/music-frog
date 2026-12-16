# 0.80 NSH 界面推进

> 层级：L2

只登记已落地的行为和复跑方式。无头回归使用隔离的合成 owner，不等同于真机、发版或完整跨平台视觉认证。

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

### 2026-12-16 · Subscription refresh state and real-window log follow-through

- NSH subscription refresh: the row and batch actions share one in-flight gate, including while a filter hides the row or the page is reopened. Progress and results are bound to the active owner, so a late failure cannot disable a row with the same ID in a new owner. A retry names the failed row or batch; a failed status read offers to reread status, not to fetch the subscription again. A version change from the owner is required to say it updated. A terminal reply with no observed change (including a possible not-modified result) is reported without a success claim.
- The existing Slint card action was checked as a comparison: its settings/action sheet contains a row refresh targeting that profile. No Slint change in this batch and no actual subscription fetch performed.
- App source `21f9af18a8ac024adf9fe8dd0b5e1b951fa32f35` (tree `0f875ad0c81cf2c8977a419bc2eab74b1c564cc6`), Linux offline `cargo nextest run --locked --offline -p infiltrator-nsh --no-default-features --features launcher-shell,headless-tests --profile default --test-threads 1`: run `0a649666-cc54-4ff2-b27d-19e33a5ef171`, 215/215, 0 skipped. Targeted integration test `--test profile_subscription_refresh` covers four paths; the cbb baseline failed the remount, same-ID owner switch and row/batch overlap cases with the same synthetic owner. Formatting, line/import, i18n, CI-trigger and test-policy guards passed.
- Native Logs confirmation used source `ebeab51a3315f27ba3438065ec5c20097920e53b`, ELF SHA-256 `f6b03e8dd997030370373e56dc5bc2ae348a2d03b0d35e4c322691f9748377ff` in an isolated Linux Xvfb window (1180×780 and 720×480). Search/placeholder contrast was about 1.20:1 at cbb and 14.866:1 after. Actual keyboard input kept `cedar` after 1.8 s; actual Clear search clicks restored the hint; without clicking the field again, `willow` was received; a second clear succeeded. Clear logs was not used. The scoped observations are described in the replay matrix; no live source was present and no real core traffic, updated configuration or actual account is claimed.
