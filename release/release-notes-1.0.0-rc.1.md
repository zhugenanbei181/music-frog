# MusicFrog Infiltrator 1.0.0-rc.1 — 预发布说明

> 层级：L3

**1.0.0-rc.1** 是七个引擎中性（engine-neutral）crate 的**首个候选版本**，
用于在正式 `1.0.0` 之前冻结七个包的公开 API 并验证发布链。产品 crate 仍随工作区
版本演进，与本候选**两条独立版本线**。

## 1. 这一版冻结什么

七个中性 crate 首次各自拥有独立版本，并冻结到 `1.0.0-rc.1`：

`lurker-core-contract` → `lurker-core-ports` → `lurker-engine-runtime`
→ `lurker-profile-store` → `lurker-ui-presentation` → `mihomo-driver` → `singbox-driver`

版本冻结为**一次身份变更**：既已决定独立版本线，就不得与产品工作区版本互相回退。
语义化兼容由 `scripts/quality/semver-compat-guard.py --mode check` 对基线
`scripts/quality/semver-baseline.json` 守住公开 API 签名。

## 2. 发布链与验证

- 发布顺序由 `scripts/quality/publish-order-guard.py` 从依赖图推导，不是约定。
- 本地演练：`bash scripts/neutral-crate-release.sh dry-run`，全链应报
  `ok=7 / order-gate=0 / packaging-failure=0`。
- 候选校验和清单：`release/checksums.json`（每个 `.crate` 的 SHA-256 与文件清单）。
- 签名草案：[`gpg-signing-draft.md`](gpg-signing-draft.md)（真实签名材料属用户持有，不随本仓分发）。

## 3. 产品面覆盖（发布链的下游）

- **桌面**：Iced / Bevy / Slint 三表面，Linux（AppImage / `.deb` / tarball，x86_64 与 aarch64）、
  Windows（NSIS 安装包与 ZIP，x86_64 / arm64）。
- **Android**：Compose / Bevy / Slint 三 flavor APK（arm64-v8a、x86_64）。
- **引擎**：Mihomo 内核与 sing-box，均经引擎中性 Core 管理。

## 4. 升级与消费

- 消费方按精确版本声明七个中性 crate（例如 `lurker-core-contract = "1.0.0-rc.1"`）。
- 任何设备只需 crates.io 公开读权限即可解析，不依赖私有 Git 源。
- 锁文件（`Cargo.lock`）应解析到 registry 源；`public-registry-dependency-guard` 拒绝回退到 git 源。

## 5. 本候选的边界

- 本条只登记**中性 crate 候选**与三件发布物料；桌面应用与 Android 的候选/正式版
  说明、`v1.0.0` tag、docs.rs 构建回执与 crates.io 上架回执属后续发布批次。
- iOS **0.70 不交付产品载体**（平台矩阵已裁决，仅保留 Rust host seam）。
- 真实 GPG 签名、受控 tag 与用户 secrets 仍属外部环境。
