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
