# infiltrator-nsh

> 层级：L3

Shell：第四个桌面表面，纯 Rust NSH（Native Shell）0.9 应用，不链接 JavaScript VM。表面只持有呈现状态：渲染宿主发布的 `SurfaceSnapshot`，并通过共享 `CommandIntent` 提交意图；业务事实与文案投影全部来自共享 owner（生命周期、路由意图与核心控制经既有 presentation 投影渲染，与其它桌面表面同一真源）。

当前进度：全部 18 条路由均有真实页面（侧栏、Overview 与其余共享页、折叠四页、Traffic/Editor/Runtime 表面本地页），全部经真实桌面产品会话消费快照事实，只渲染快照与 typed 意图支撑的控件，未接线处不渲染假控件。仍未接线（如实登记，不冒充完成）：Logs 滚动跟随（NSH 无滚动视口观测面）；Profiles 剪贴板导入通道与 fetch 设置/调度/过滤面板；Settings 内核通道切换、控制器设置、开机自启动写入（尚无共享意图）、MTU 行及调色/侧栏视觉应用；Dns hosts 编辑、泄漏查询与引导解析器列表；Editor Mixin/过滤边栏与文档诊断；Sync 凭证编辑、字段级合并与快照恢复流；Traffic canvas 图表与下钻树（现为逐桶文本行）；Proxies 延迟历史时间线与检查模态形态（现为行内展开）。像素回执（standard/compact 双视口）尚未取得（统一验证批次待跑），本表面全部结论保持「部分」；Iced 在 NSH 全页等价并验真前保留，不提前删除。

构建与运行：`cargo run -p infiltrator-nsh`；无头行为测试在 `tests/flows.rs`。`desktop-backend` 特性装配共享桌面产品会话（`infiltrator-desktop`）与各平台运行后端。
