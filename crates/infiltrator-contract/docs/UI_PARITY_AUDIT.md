# 跨表面平权与验收

> 层级：L2

0.80 只发行 Shell（NSH）和 Lumen（Slint），桌面和 Android 都使用这两个产品标识。场景验收面向两个产品单独进行，版本、架构和发行通道均不可互相代替。

## 规则

- 意图、结果、失败和业务状态由中性 contract/domain/application 定义；不按 UI toolkit 分支。
- 各表面实现相同语义、结果、取消和恢复路径。危险操作须独立确认；布局和输入可不同，但操作必须同等可达。

## 证据

| 层 | 必须证明 | 不足以证明 |
| --- | --- | --- |
| L1 contract | 共享命令、结果和投影行为 | 类型或函数存在 |
| L2 scenario | 各表面真实控件路径及适用状态分支 | 仅导航或提交命令 |
| L3 visual | 桌面各表面标准与紧凑视口的激活渲染、边界和交互区域（Android 需实际交互回执） | 静态截图或旧构建 |

取消须无副作用；失败须可恢复。完整操作细节由产品 UI 展示，不能用 Toast、静默写入或隐藏入口替代。

## 唯一登记与验收

- 场景身份和适用分支来自 [`FeatureId::ALL`](../src/parity.rs)；[`cross_surface_manifest.tsv`](../../../scripts/parity/cross_surface_manifest.tsv) 登记跨表面页面，[`feature_evidence.tsv`](../../../scripts/parity/feature_evidence.tsv) 登记精确行为测试。
- [`resolve_surface_evidence.py`](../../../scripts/parity/resolve_surface_evidence.py) 对照编译后的目录与 nextest 测试 ID，检查归属、缺项和分支。
- [`visual_receipts.py`](../../../scripts/parity/visual_receipts.py) 校验激活帧、视口与交互几何；[`product_build.py`](../../../scripts/parity/product_build.py) 绑定二进制和实际构建输入。
- 发布验收须为桌面各表面选择具体构建并具备标准、紧凑视口回执，Android 表面须具备交互截图回执。`pending` 是缺口；完整流程见 [parity 工具说明](../../../scripts/parity/README.md)。

## 响应式契约

断点由 `infiltrator-contract::responsive_viewport` 定义；视口变化不得删减操作。

| 视口 | 宽度 | 导航 |
| --- | --- | --- |
| Compact | `< 600px` | BottomNav |
| Medium | `600–839px` | Rail |
| Expanded | `840–1199px` | Standard |
| Ultra | `≥ 1200px` | Wide |

实现边界见 [NSH](../../infiltrator-nsh/README.md) 与 [Slint](../../infiltrator-slint/docs/SURFACE.md)。历史截图不作为 0.80 的通过回执。
