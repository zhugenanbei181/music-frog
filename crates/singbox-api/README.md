# singbox-api

> 层级：L3

产品侧 sing-box adapter：从打包证据锁与逐 operation 声明文件构建 `CoreCapabilityProvider`，并承载依赖产品端口的 scoped controller adapter（当前为 Connections）。纯 controller 传输、readiness、outbound/routing 观测与进程监督仍在 neutral `singbox-driver`。

引擎实现（Clash API 客户端、controller preflight、readiness、outbound/routing adapter、进程监督、JSON codec、版本探测）已迁入中性 `singbox-driver`；本 crate 不保留这些实现副本，也不 re-export driver 类型。Connections 依赖 `infiltrator-ports` / `infiltrator-domain`，因此按产品 adapter 边界留在本 crate，不进入 publishable neutral driver。

当前锁定的 `x86_64-unknown-linux-gnu` / v1.14.7 / adapter revision 1 证据授权 `outbound.list`、`outbound.select`、`outbound.probe`、`routing.get_intent`、`connection.list` 与 `connection.close`。证据来自锁定的官方归档与二进制 SHA-256：driver 的四项真实进程证明（API 握手、节点测速、流量分发、选择器写回读回）、产品级 typed smoke（生命周期、配置校验/读回、outbound inventory/select、routing 观测与写入拒绝），以及 Connections 的真实 `GET /connections`、单条 `DELETE /connections/{id}`、`DELETE /connections` 与 readback。sing-box 的真实字段 `upload`/`download` 分别映射到共享 `Connection.upload`/`download`，没有从 totals、速率或本地时钟臆造计数。其他 target 与版本不从这份证据外推；routing 写入、profile/config 写入、rule-provider 与 geo 仍为 typed `Unsupported`。

**0.70 明确不纳入**：rule-provider / proxy-provider 与 Geo database update。锁定的 v1.14.7 Clash API provider 路由仍是空壳（列表为空、按名 404、rule-provider PUT 只回 204），Geo 路由表没有更新端点；产品也没有第二套 typed owner，因此不能从同名 API 或 mock 推断支持，UI 不得私加入口。Connections 已由 `REL-0705c1a` 单独收口：产品根必须安装同一 owner 的 `SingBoxConnectionPort`，surface pump 与 command application 消费同一 typed port。
