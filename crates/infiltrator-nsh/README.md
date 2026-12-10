# infiltrator-nsh

> 层级：L3

Shell：第四个桌面表面，纯 Rust NSH（Native Shell）0.9 应用，不链接 JavaScript VM。表面只持有呈现状态：渲染宿主发布的 `SurfaceSnapshot`，并通过共享 `CommandIntent` 提交意图；业务事实与文案投影全部来自共享 owner（生命周期、路由意图与核心控制经既有 presentation 投影渲染，与其它桌面表面同一真源）。

当前进度：全部 18 条路由均有真实页面（侧栏、Overview 与其余共享页、折叠四页、Traffic/Editor/Runtime 表面本地页），全部经真实桌面产品会话消费快照事实；各页深层功能（搜索/过滤、批量测速、规则编辑、完整代码编辑器保存、图表等）按页分片补齐中，未接线处不渲染假控件。

构建与运行：`cargo run -p infiltrator-nsh`；无头行为测试在 `tests/flows.rs`。`desktop-backend` 特性装配共享桌面产品会话（`infiltrator-desktop`）与各平台运行后端。
