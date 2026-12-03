# GPG 签名草案（1.0.0-rc.1）

> 层级：L3

本条是 **签名草案文本**，不是真实签名。它登记「要签什么、用什么身份、怎么签、怎么验」，
以及本机可复算的部分与仍依赖用户材料的部分。真实 GPG 私钥、crates.io 上架回执与
`v1.0.0` 受控 tag 属外部环境，见 [未来佛](../todos/CODE_TODO_FUTURE.md) `PUB-006.5`，
本条不伪造。

## 1. 要签的产物

七个中性 crate 的 `.crate` 归档（与 `checksums.json` 逐条对应）：

| crate | 版本 | 归档路径 | 校验和 |
| --- | --- | --- | --- |
| `lurker-core-contract` | `1.0.0-rc.1` | `target/package/lurker-core-contract-1.0.0-rc.1.crate` | 见 `checksums.json` |
| `lurker-core-ports` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |
| `lurker-engine-runtime` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |
| `lurker-profile-store` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |
| `lurker-ui-presentation` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |
| `mihomo-driver` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |
| `singbox-driver` | `1.0.0-rc.1` | 待按序发布后补 | 见 `checksums.json` |

## 2. 签名身份

签名身份由用户持有，仓库不保存、不推导、不写死：

- **GPG 主密钥指纹**：`<USER_GPG_FINGERPRINT>`（由发布方填写，签前核对）。
- **签名子密钥**：发布用签名子密钥（`--detach-sign` / `cargo sign` 只做分离签名，私钥不随产物分发）。
- **密钥口令**：仅经环境变量注入，不进仓库、不进日志、不进命令行。

## 3. 签名流程（草案）

对每个已打包的 `.crate` 做分离签名（ASCII-armored，便于在清单中登记）：

```bash
gpg --local-user "$GPG_FINGERPRINT" --armor --detach-sign \
    --output "release/<crate>-1.0.0-rc.1.crate.asc" \
    target/package/<crate>-1.0.0-rc.1.crate
```

若使用 crates.io 的 `cargo-sign` 路径，则对每个 crate 执行
`cargo sign -p <crate> --allow-dirty`，签名产物由发布工具登记到发布清单。
两种方式的判据一致：**产物与签名成对归档，缺任一项即视为未签名**。

## 4. 验证流程（草案）

```bash
# 校验归档哈希
sha256sum -c <(jq -r '.records[] | select(.sha256 != null) | "./\(.artifact)  \(.sha256)"' release/checksums.json)

# 校验签名归属与完整性
gpg --verify release/<crate>-1.0.0-rc.1.crate.asc target/package/<crate>-1.0.0-rc.1.crate
```

## 5. 诚实边界

- 本条只交付**草案**：签名命令、身份要求与验证流程已写明，**未产生任何 `.asc` 真实签名**。
- `checksums.json` 中六个 crate 当前为 `order-gate`：`cargo package --locked` 需要其前序
  neutral 依赖已按序发布，属本机可复算的发布序门，不是打包缺陷。首个 crate
  `lurker-core-contract` 已真实打包并登记 SHA-256。
- 真实签名材料（GPG 私钥/口令）与 crates.io 上架回执属外部环境，不在本条伪造。
