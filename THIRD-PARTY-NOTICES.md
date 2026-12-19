# THIRD-PARTY NOTICES / 第三方组件声明

> 层级：L1

This repository redistributes or vendored-builds the following third-party
content. Each item keeps its upstream license. / 本仓库包含以下第三方内容，
均遵循其上游许可协议。

## Optional Concord desktop integration / 可选桌面集成

[Concord](https://github.com/concord-net/concord/releases/tag/v0.1.0%2B3)
(v0.1.0+3, GPL-3.0-or-later) is a separate program supplied by the user.
This branch includes an independent driver and checksums; it does not
vendor, link or bundle the upstream executable. See the [driver guide](crates/concord-driver/README.md).

## 1. mihomo core binaries (fetched, not tracked)

- Source: official releases of [MetaCubeX/mihomo](https://github.com/MetaCubeX/mihomo),
  pinned to **v1.19.34** (<https://github.com/MetaCubeX/mihomo/releases/tag/v1.19.34>).
- The repository does not carry these binaries in version control. `vendor/` is a
  local download cache populated by `scripts/fetch-mihomo.sh`; `packaging/mihomo-assets.json`
  is the only authoritative version/digest manifest and every archive and extracted
  binary is SHA-256 verified before use. Unmodified / 未作任何修改。
- License: **GPL-3.0** — per the upstream `LICENSE` file and README
  ("This software is released under the GPL-3.0 license").
  Copyright (c) the MetaCubeX/mihomo authors.
- Android APKs still redistribute the verified Android binaries fetched at build time;
  the GPL-3.0 obligation applies to those artifacts, not to the absent cache files.
- Upstream additionally requires that downstream projects not affiliated with
  MetaCubeX do not use the word "mihomo" in their project names (upstream
  README). This repo does not use it in the project name; the vendored file
  names above merely mirror the upstream release asset names. / 上游 README 另有
  约定：非 MetaCubeX 关联的下游项目名称不得包含 “mihomo”。本仓库项目名未使用该词，
  vendor 文件名仅沿用官方发布产物名称。

## 2. Retired vendored assets / 已退役的第三方资源

The zashboard dashboard build (`webui/mihomo-manager-ui/dist/`, MIT, ©
Zephyruso) and the Vue admin panel (`webui/config-manager-ui/`) were
removed in release/0.20 together with the Tauri host. Their license
notices applied to the vendored copies while they existed; nothing from
them is redistributed any longer. / zashboard 仪表盘与 Vue 管理面板已随
Tauri 宿主于 release/0.20 一并移除，本仓库不再分发其任何产物。

## 3. Scope / 范围说明

This file covers vendored binaries and prebuilt third-party assets. Rust
crates and npm packages are dependencies declared in `Cargo.toml` /
`package.json` files and are governed by their own licenses. The Bevy
dependency stack for the desktop client is recorded below; other Rust crates
and npm packages remain governed by their own declarations. / 本文件覆盖入库的
二进制与预构建第三方资源；Rust crate 与 npm 依赖以其各自声明文件及许可证为准。
Bevy 桌面客户端的依赖栈另行登记于下方；其余依赖以各自声明为准。

## 3.1 AppImage packaging toolchain (fetched, not tracked)

Linux packages embed the AppImage type 2 runtime. The builder and runtime are
downloaded at packaging time, verified against SHA-256 and, for the runtime,
against the upstream detached signature. Neither binary is tracked.

| Component | Version | Upstream license |
|---|---|---|
| AppImage type 2 runtime (`runtime-x86_64`, `runtime-aarch64`) | 20251108 | MIT, © 2004-23 probonopd; the upstream `LICENSE` also records the statically linked musl libc, libfuse, squashfuse, libzstd and zlib notices |
| `appimagetool` (`appimagetool-x86_64.AppImage`, `appimagetool-aarch64.AppImage`) | 1.9.1 | Upstream `LICENSE`, © AppImage contributors; used unmodified as a build tool and not shipped inside product AppImages |

The authoritative URLs and digests for both components live in
`packaging/linux/appimage/appimage-toolchain.json`.

## 4. Fonts shared by the native UI products (`crates/infiltrator-shared/assets/fonts/`)

The Iced and Bevy desktop/mobile clients embed the following shared fonts at
build time (`include_bytes!`; Inter and JetBrains Mono are under the **SIL Open
Font License 1.1** with the standard font-name reservation clause):

| File | Typeface / upstream | Version | License |
|---|---|---|---|
| `Inter-Regular.ttf`, `Inter-Medium.ttf`, `Inter-SemiBold.ttf` | [Inter](https://github.com/rsms/inter) by Rasmus Andersson | v4.1 | SIL OFL 1.1 |
| `JetBrainsMono-Regular.ttf` | [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) by JetBrains | v2.304 | SIL OFL 1.1 |
| `CJK-Regular.ttf`, `CJK-Medium.ttf`, `CJK-SemiBold.ttf` | HarmonyOS Sans SC 400/500/600, Huawei Device Co., Ltd. | Copyright 2021 | HarmonyOS Sans Fonts License Agreement |

- Inter is the default UI face (Regular / Medium / SemiBold map to
  `font::Weight::Normal / Medium / Semibold`); JetBrains Mono is used for
  latency and throughput numerals (tabular digits) via
  `crates/infiltrator-iced/src/view/theme.rs` (`MONO`).
- Unmodified copies of the upstream release TTFs (checksums recorded at
  vendoring time in the PR that added them). The OFL 1.1 texts are available
  from the upstream repositories linked above
  (<https://github.com/rsms/inter/blob/master/LICENSE.txt>,
  <https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt>).
- Reserved Font Names: none invoked; files keep their upstream names.
- The three unmodified HarmonyOS Sans SC faces are the CJK family's physical
  400/500/600 inventory. The complete agreement is kept at
  `crates/infiltrator-shared/assets/fonts/HarmonyOS-Sans-LICENSE.txt`; the
  required product attribution is displayed in the shell/settings UI. Slint
  registers all seven shared faces through the generated `design-type.slint`
  adapter and requests them only through typed `TextRole`s.

## 5. Shared functional icons (`crates/infiltrator-shared/assets/ui/`)

The 30 monochrome stroke icons in `crates/infiltrator-shared/assets/ui/iced/svg/`
are original hand-written SVGs modeled on the **Lucide** icon style
(24x24 viewBox, `stroke-width="2"`, round caps/joins, `fill="none"`,
`stroke="currentColor"`). Lucide itself is ISC-licensed; these files are not
copies of upstream path data and are distributed with this project's license.
For attribution of inspiration: <https://lucide.dev> (ISC).

The 10 white-ink 64px PNG plates in `assets/ui/bevy/png/` are renderer-ready
rasters derived from that SVG set. The imported Lumen SVGs and the flag
source assets carry the license files beside the shared catalog entries; their exact
IDs, formats, variants, and provenance are recorded in
`crates/infiltrator-shared/assets/asset-catalog.json`.

## 6. Country flags (`crates/infiltrator-shared/assets/flags/`)

The shared flag inventory is drawn from **flag-icons** (`flags/4x3/`, MIT;
license kept as `flags/LICENSE-FLAG-ICONS`), renamed to ISO 3166-1 alpha-2
codes. Three codes flag-icons does not publish (`ac`, `ea`, `ta`) keep squared
derivatives of the former Twemoji artwork (CC BY 4.0; license kept as
`flags/LICENSE-GRAPHICS`). Every file is one full-bleed 4:3 rectangle with
square corners; per-file provenance is recorded in the shared asset catalog.

The imported Slint screen and its reference source are retained under
`crates/infiltrator-slint/lumen-source/`; the archive hash and per-file import
manifest are recorded in `lumen-source/SOURCE_IMPORT_MANIFEST.json`. The
upstream project README in the supplied archive states that Lumen is MIT
licensed, but the archive did not contain a separate Lumen `LICENSE` file.
Infiltrator keeps that attribution and records the upstream statement in the
About view; this notice does not claim that an upstream license text was
included in the archive. The vendored Material Slint component package keeps
its own license at `crates/infiltrator-slint/lumen-source/material-1.1.0/LICENSE.md`.

## 7. Native Shell UI framework (NSH)

The [NSH](https://github.com/longbridge/nsh) family of native UI crates
(`nsh-core` 0.10.1, `nsh-base` 0.10.1 and the matching platform hosts)
is used under Apache-2.0. Android builds stage the upstream Java runtime
from the pinned crate; see [Android packaging](android/docs/README.md).
Older Bevy / Iced packages and their notices remain in the 0.71 history;
these renderers are not distributed by the 0.81 workspace.

## 8. Optional ECMAScript engine (`boa_engine`, DUAL-10-01 §5)

- Source: [`boa-dev/boa`](https://github.com/boa-dev/boa), crate
  `boa_engine` **0.22.0**, declared as an **optional** workspace dependency and
  pulled in by the `script-engine-boa` feature, which is part of the default
  feature set. The default `cargo build` / `cargo nextest` graph **does**
  compile and link it; an explicit `--no-default-features` build drops it. /
  由默认特性 `script-engine-boa` 引入，默认构建即编译、链接；显式
  `--no-default-features` 可退回纯指令 DSL。
- License: **Unlicense OR MIT** (upstream `boa_engine` manifest); the MIT arm
  is in the `license-guard.py` whitelist. Its pure-Rust transitive crates
  (`boa_ast`, `boa_gc`, `boa_interner`, `boa_macros`, `boa_parser`,
  `boa_string`, `icu_normalizer` and friends) keep their own upstream licenses
  (MIT / Apache-2.0 / ICU and similar permissive terms) and are governed by
  their own manifests, per §3 above.
- Purpose: real ECMAScript interpretation behind the shared `ScriptEnginePort`
  seam. The sandbox does not currently enforce a heap quota or instruction-budget
  timeout.

## 9. Slint UI framework (`slint`, `slint-build`)

- Source: crates.io, upstream [slint-ui/slint](https://github.com/slint-ui/slint),
  pinned to the latest stable `1.19.1` release in `Cargo.toml` and `Cargo.lock`.
  Product integration and platform build entry points are documented in the
  [Slint crate guide](crates/infiltrator-slint/README.md).
- The upstream crate manifests declare
  `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`.
  The selected distribution terms and accompanying license texts must follow
  Slint's upstream license materials; the Rust crates are fetched at build time
  and are not vendored in this repository.

## 10. Android host tunnelling stack (`tun2proxy`, `tun2`, `tun`, `socks5-impl`)

- Source: crates.io, pinned by `Cargo.lock`: `tun2proxy` 0.8.7 and `tun2` 4.0.0
  are direct dependencies of the Android host crate
  (`crates/infiltrator-android/Cargo.toml`); `socks5-impl` 0.10.3 and `tun`
  0.8.15 are pulled in by `tun2proxy`.
- License: **`socks5-impl` is GPL-3.0-or-later**; `tun2` 4.0.0 and `tun`
  0.8.15 are under the WTFPL, and the remaining crates are MIT/Apache-2.0.
  The copyleft crate is the one
  item in the cargo graph that is not permissive, so it is the only one that
  needs a per-crate exception in `deny.toml`; the disclosure lives here and
  the open item is tracked in the engineering ledger.
- Why it is here: the Android host opens the userspace tunnel through this
  stack, so the crate is compiled into the shipped APK. **Distribution-model
  adjudication (2026-10-24, ENG-003.1): the release explicitly ships the
  corresponding license text and source offer.** Every release build carries
  the GPL-3.0 text and this disclosure at
  `android/app/src/main/assets/third-party/` (`NOTICES.md` +
  `LICENSE-GPL-3.0.txt`), and the corresponding source ships with each public
  release tag of this repository. Replacing the SOCKS5 client leg with a
  self-held implementation remains the tracked long-term exit — it is what
  would delete the `deny.toml` exception. Do not remove this section while
  the dependency is still in the lock file.
