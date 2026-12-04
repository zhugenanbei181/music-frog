# Release 物料

> 层级：L3

本目录是 `1.0.0-rc.1` 候选的**发布物料真源**，对应看板 [`REL-0722`](../todos/CODE_TODO.md)
与 [`PUB-006.12`](../todos/CODE_TODO.md)。前三件物料本机可生成、可复算。

`signing-identity.json` 是发布签名身份台账：它的值是**用户持有的那把持久 keystore 的证书指纹**，
因此只能在钥匙落到本机之后由 `--record` 登记，不得凭猜测填写，也不得从某个已发布 APK 反推。
Android 的 release 证书是自签名的，所以这把钥匙本身**不需要向任何机构申请**——
`bash scripts/release-bootstrap-keystore.sh` 在本机即可生成，产物写在**仓库之外**的
`$HOME/.local/share/musicfrog-release`，本目录只留公开指纹与历史断代。

## 物料清单

| 文件 | 内容 | 生成方式 |
| --- | --- | --- |
| `checksums.json` | 七个中性 crate 的 `.crate` 归档 SHA-256、文件清单与发布序状态 | `python3 scripts/blocked/publish_chain.py --mode checksums --allow-dirty --json release/checksums.json` |
| `gpg-signing-draft.md` | GPG 签名草案：签什么、用什么身份、怎么签、怎么验 | 人工登记（真实签名属用户材料） |
| `release-notes-1.0.0-rc.1.md` | `1.0.0-rc.1` 预发布说明 | 人工登记 |
| `signing-identity.json` | **唯一发布签名身份**：允许的签名证书 SHA-256（`pending` / `established`）与已发布版本的历史签名披露。当前为 `established`，`a360de84d6f3c39c…` | 无钥匙时先 `bash scripts/release-bootstrap-keystore.sh`（自带 `--record`）；已有钥匙则 `RELEASE_KEYSTORE_PASSWORD=… python3 scripts/release_signing_identity.py --record --keystore PATH --alias NAME`；自洽校验 `--check`，产物比对 `--verify`，发布说明段落 `--release-notes-section` |

## 复算

```bash
python3 scripts/blocked/publish_chain.py --mode checksums --allow-dirty --json release/checksums.json
```

`--allow-dirty` 是唯一新增的显式开关：本仓按纪律不提交，工作树始终未提交，
`cargo package` 默认拒绝未提交改动。它是**演练前置条件**而非打包缺陷，
分类沿用 `neutral-release-guard` 的 `dirty-tree` / `order-gate` 类型，不算 `packaging-failure`。

## 诚实边界

- `checksums.json` 中 `lurker-core-contract` 已真实打包并登记 SHA-256；其余六个为
  `order-gate`：`cargo package --locked` 需要其前序 neutral 依赖按序发布，属发布序门，
  不是缺陷。全链校验和须在按序发布后重跑补全。
- 本目录**不含真实 GPG 签名、私有密钥或 crates.io 上架回执**；那部分属用户材料与受控 tag。
- 台账里的是**公开证书指纹**，任何人用一个已发布 APK 都能读到，因此入库不构成机密外泄；
  私钥与口令只存在于仓库之外，且被 `.gitignore` 与 `release-signing-material-guard` 双重拦在提交之外。
- iOS 0.70 不交付产品载体，见平台矩阵裁决。
