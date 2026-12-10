# infiltrator-nsh

> 层级：L3

Shell：第四个桌面表面，纯 Rust NSH（Native Shell）0.9 应用，不链接 JavaScript VM。表面只持有呈现状态：渲染宿主发布的 `SurfaceSnapshot`，并通过共享 `CommandIntent` 提交意图；业务事实与文案投影全部来自共享 owner（生命周期、路由意图与核心控制经既有 presentation 投影渲染，与其它桌面表面同一真源）。

当前进度：侧栏（共享导航注册表全量目的地）、Overview 页（生命周期、路由意图、上下载速率与连接数、核心版本、启停控制）已接入真实桌面产品会话；其余页面按路由逐页迁移，未迁移页面明确显示尚未迁移，不借用其它页面的事实。

构建与运行：`cargo run -p infiltrator-nsh`；无头行为测试在 `tests/flows.rs`。`desktop-backend` 特性装配共享桌面产品会话（`infiltrator-desktop`）与各平台运行后端。
