# THIRD-PARTY NOTICES / 第三方组件声明

> 层级：L1

This repository redistributes or vendored-builds the following third-party
content. Each item keeps its upstream license. / 本仓库包含以下第三方内容，
均遵循其上游许可协议。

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

## 6. Bevy 0.20.1 engine family (`bevy` facade + sub-crates)

- Source: crates.io, upstream [bevyengine/bevy](https://github.com/bevyengine/bevy),
  pinned by `Cargo.lock` to **0.20.1**. The crates are not vendored into
  this repository; they are pulled from crates.io at build time. / 不随仓库分发，
  构建时由 cargo 自 crates.io 拉取。License 逐个实证自本机
  `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/<name>-<version>/Cargo.toml`
  的 `license` 字段。
- Members (all at 0.20.1): `bevy` (facade), `bevy_internal`, `bevy_a11y`,
  `bevy_android`, `bevy_app`, `bevy_asset`, `bevy_asset_macros`, `bevy_camera`,
  `bevy_clipboard`, `bevy_color`, `bevy_core_pipeline`, `bevy_curve`,
  `bevy_derive`, `bevy_diagnostic`, `bevy_ecs`, `bevy_ecs_macro_logic`,
  `bevy_ecs_macros`, `bevy_encase_derive`, `bevy_extract`,
  `bevy_extract_macros`, `bevy_gizmos`, `bevy_gizmos_macros`,
  `bevy_gizmos_render`, `bevy_image`, `bevy_input`, `bevy_input_focus`,
  `bevy_light`, `bevy_log`, `bevy_macro_utils`, `bevy_material`,
  `bevy_material_macros`, `bevy_math`, `bevy_mesh`, `bevy_picking`,
  `bevy_platform`, `bevy_ptr`, `bevy_reflect`, `bevy_reflect_derive`,
  `bevy_render`, `bevy_render_macros`, `bevy_scene`, `bevy_scene_macros`,
  `bevy_shader`, `bevy_shape`, `bevy_sprite`, `bevy_sprite_render`,
  `bevy_tasks`, `bevy_text`, `bevy_time`, `bevy_transform`, `bevy_ui`,
  `bevy_ui_render`, `bevy_ui_widgets`, `bevy_utils`, `bevy_window`,
  `bevy_winit`.
- License: **MIT OR Apache-2.0** (dual-licensed, same expression for every
  member above), © Bevy contributors — see the upstream repository for the
  full license texts. / 上游全体子 crate 统一双许可 MIT OR Apache-2.0。
- Companion crates maintained alongside Bevy (also **MIT OR Apache-2.0**):
  `variadics_please` 2.0.0 ([bevyengine/variadics_please](https://github.com/bevyengine/variadics_please),
  used by `bevy_app`/`bevy_ecs`/`bevy_render` etc.) and `web-task` 1.1.3
  ([NthTensor/web-task](https://github.com/NthTensor/web-task), wasm task
  backend of `bevy_tasks`).

## 7. wgpu 30 / naga 30 rendering stack (added by `bevy_render`)

- Source: crates.io, upstream [gfx-rs/wgpu](https://github.com/gfx-rs/wgpu)
  (all `wgpu*` and `naga` crates). Pinned by
  `Cargo.lock`. / 同上，构建时自 crates.io 拉取，license 实证自本机 vendored
  源码的 `Cargo.toml`。
- Note: the iced client already brought `wgpu`/`naga` **27.x**; the entries
  below are the **30.x** set added with bevy 0.20.1. Both generations
  coexist in `Cargo.lock`. / 27.x 系 iced 原有；下述为 bevy 新增的 30.x
  条目，两代并存。
- Core (all **MIT OR Apache-2.0**): `wgpu` 30.0.2, `wgpu-core` 30.0.2,
  `wgpu-hal` 30.0.2, `wgpu-types` 30.0.2, `wgpu-core-deps-apple` 30.0.2,
  `wgpu-core-deps-windows-linux-android` 30.0.2, `wgpu-naga-bridge` 30.0.2,
  `naga` 30.0.2, `naga-types` 30.0.2.
- WESL shader language support (new with the 0.20 render stack, all **MIT OR
  Apache-2.0**, upstream [wesl-lang/wesl](https://github.com/wesl-lang/wesl)):
  `wesl` 0.6.0, `wesl-core` 0.1.0, `wesl-macros` 0.6.0, `wgsl-parse` 0.6.0,
  `wgsl-types` 0.6.0, and their parser dependency `unsynn` 0.3.0.
- Transitive additions (new name or new version entry, added by the stack
  above):
  - `codespan-reporting` 0.13.1 — **Apache-2.0**
    ([brendanzab/codespan](https://github.com/brendanzab/codespan); the older
    0.12.0 entry predates bevy). Pulls `termcolor` 1.4.1 — **Unlicense OR
    MIT** ([BurntSushi/termcolor](https://github.com/BurntSushi/termcolor)).
  - `spirv` 0.4.0+sdk-1.4.341.0 — **Apache-2.0** (SPIRV-Registry headers
    binding, via `naga`).
  - `bit-set` 0.10.0 / `bit-vec` 0.9.1 — **Apache-2.0 OR MIT** (via `naga`;
    the older `bit-set` 0.8.0 / `bit-vec` 0.8.0 pair is still locked by
    `naga` 27 for the iced stack).
  - `pp-rs` 0.2.1 — **BSD-3-Clause** (optional preprocessor used by `naga`
    only when its `glsl-in` feature is enabled; this workspace does not
    enable it, so `pp-rs` is not in `Cargo.lock` and is listed for
    completeness only).
  - `petgraph` 0.8.3 — **MIT OR Apache-2.0** (via `tree_magic_mini` /
    `wl-clipboard-rs`); `weak-table` 0.4.0 — **MIT** (via `bevy_render`).
  - `gpu-allocator` 0.28.0 — **MIT OR Apache-2.0**
    ([Traverse-Research/gpu-allocator](https://github.com/Traverse-Research/gpu-allocator));
    `presser` 0.3.1, `range-alloc` 0.1.5, `raw-window-metal` 1.1.0 — **MIT OR
    Apache-2.0** (via `wgpu-hal`).
  - `objc2-metal` 0.3.2 — **Zlib OR Apache-2.0 OR MIT** (macOS Metal
    bindings, version bump via `wgpu-hal`).
  - `rectangle-pack` 0.4.2 — **MIT/Apache-2.0** (via `bevy_image`).

## 8. Text & layout stack added with `bevy_text` / `bevy_ui`

- Source: crates.io; license fields verified from the vendored registry
  checkouts as above. / 来源 crates.io，license 逐个实证自本机 vendored 源码。
- Parley family (upstream
  [linebender/parley](https://github.com/linebender/parley), used by
  `bevy_text`): `parley` 0.11.1, `parley_data` 0.11.1, `fontique` 0.11.1,
  `parlance` 0.1.2 — all **Apache-2.0 OR MIT**. Slint 1.19.1 brings a
  **second, newer** line of the same family (`parley` 0.12.0,
  `parley_data` 0.12.0, `parley_engine` 0.12.0, `parley_emoji` 0.12.0,
  `fontique` 0.12.0); `parley_emoji` 0.12.0 is **MIT**. Both lines
  coexist in `Cargo.lock` because Bevy pins the 0.11 line and Slint the
  0.12 line.
- Font parsing ([googlefonts/fontations](https://github.com/googlefonts/fontations),
  version bumps via parley/cosmic-text): `skrifa` 0.44.0, `read-fonts` 0.41.0,
  `font-types` 0.12.7 (older `skrifa` 0.37.0, `read-fonts` 0.35.0,
  `font-types` 0.10.1 entries predate the upgrade) — **MIT OR Apache-2.0**;
  shaping via `harfrust` 0.12.0 — **MIT**
  ([harfbuzz/harfrust](https://github.com/harfbuzz/harfrust)); the older
  `harfrust` 0.3.2 entry predates the upgrade.
- ICU4X segmentation (unicode-org/icu4x, via `parley`): `icu_segmenter` 2.3.0,
  `icu_segmenter_data` 2.3.0, `icu_locale_fallback` 2.3.0,
  `icu_locale_fallback_data` 2.3.0 — **Unicode-3.0**. Note: Unicode-3.0
  (ICU/Unicode Consortium permissive license) is *not* in the license-guard
  whitelist set; it is registered here verbatim. / Unicode-3.0 不在
  license-guard 白名单内，此处原样登记；该许可为 Unicode 联盟的宽松许可。
- Layout ([DioxusLabs/taffy](https://github.com/DioxusLabs/taffy), used by
  `bevy_ui`): `taffy` 0.14.0 — **MIT**. Slint 1.19.1 pulls its own
  `taffy` 0.15.1; the same MIT license applies and both versions are
  locked.

## 9. Accessibility & clipboard stack added with `bevy_a11y` / `bevy_winit` / `bevy_clipboard`

- Source: crates.io; licenses verified from the vendored registry checkouts
  as above. / 来源 crates.io，license 逐个实证自本机 vendored 源码。
- AccessKit ([AccessKit/accesskit](https://github.com/AccessKit/accesskit)):
  `accesskit` 0.24.1, `accesskit_consumer` 0.38.0, `accesskit_macos` 0.26.3,
  `accesskit_windows` 0.34.0, `accesskit_unix` 0.22.1,
  `accesskit_atspi_common` 0.19.1, `accesskit_ios` 0.1.2 — all
  **MIT OR Apache-2.0**; `accesskit_winit` 0.33.2 —
  **Apache-2.0** (Apache only, unlike the rest of the family).
- Clipboard ([1Password/arboard](https://github.com/1Password/arboard), via
  `bevy_clipboard`): `arboard` 3.7.0 — **MIT OR Apache-2.0**; its Linux
  backend `wl-clipboard-rs` 0.9.5 — **MIT/Apache-2.0**
  ([YaLTeR/wl-clipboard-rs](https://github.com/YaLTeR/wl-clipboard-rs));
  `os_pipe` 1.2.3 — **MIT**; `tree_magic_mini` 3.2.2 — **MIT**.
- Note: `winit` itself is not a new dependency (the iced client already uses
  it); `bevy_winit` reuses the same locked version. / winit 非新增，iced 原有。

## 10. Other supporting crates added with the bevy stack

All pinned by `Cargo.lock`; licenses verified from the vendored registry
checkouts (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`). /
其余随 bevy 栈入锁的中小依赖，license 均实证自本机 vendored 源码。

- Log/trace stack (via `bevy_log` / `bevy_app`): `tracing-subscriber` 0.3.23
  (**MIT**), `tracing-log` 0.2.0 (**MIT**), `matchers` 0.2.0 (**MIT**),
  `nu-ansi-term` 0.50.3 (**MIT**), `sharded-slab` 0.1.7 (**MIT**),
  `lazy_static` 1.5.1 (**MIT OR Apache-2.0**), `thread_local` 1.1.10
  (**MIT OR Apache-2.0**), `tracing-oslog` 0.3.0 (**Zlib**, macOS only),
  `tracing-wasm` 0.2.1 (**MIT OR Apache-2.0**, wasm only), `valuable` 0.1.1
  (**MIT**, via `tracing-core`), `console_error_panic_hook` 0.1.7
  (**Apache-2.0/MIT**, wasm panic hook via `bevy_app`).
- Engine utilities: `approx` 0.5.1 (**Apache-2.0**), `assert_type_match`
  0.1.1, `atomicow` 1.2.0, `critical-section` 1.2.0, `disqualified` 1.1.0,
  `fixedbitset` 0.5.9, `inventory` 0.3.25, `nonmax` 0.5.5,
  `rand_distr` 0.6.0, `ron` 0.12.3
  ([ron-rs/ron](https://github.com/ron-rs/ron), asset/scene format),
  `radsort` 0.1.1, `hexasphere` 19.0.0, `const_soft_float` 0.1.4,
  `constgebra` 0.1.4, `const-fnv1a-hash` 1.1.0 (**MIT**), `heapless` 0.9.4 +
  `hash32` 0.3.1, `send_wrapper` 0.6.0 (**MIT/Apache-2.0**),
  `stackfuture` 0.3.1 (**MIT**), `offset-allocator` 0.2.0 (**MIT**) —
  all **MIT OR Apache-2.0** unless stated otherwise.
- Shader/buffer layout: `encase` 0.12.1, `encase_derive` 0.12.1,
  `encase_derive_impl` 0.12.1
  ([teoxoy/encase](https://github.com/teoxoy/encase)) — **MIT-0** (MIT without
  the attribution paragraph; registered verbatim, not in the license-guard
  whitelist set). `const_panic` 0.2.17 (**Zlib**) and `typewit` 1.15.2
  (**Zlib**) via encase/stackfuture.
- Hashing: `blake3` 1.8.9
  ([BLAKE3-team/BLAKE3](https://github.com/BLAKE3-team/BLAKE3), via
  `bevy_asset`) — **CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH
  LLVM-exception**.
- Signals: `ctrlc` 3.5.3 (**MIT/Apache-2.0**,
  [Detegr/rust-ctrlc](https://github.com/Detegr/rust-ctrlc.git), via
  `bevy_app`) and `nix` 0.32.0 (**MIT**, version bump via `ctrlc`; older
  `nix` 0.23/0.29/0.31 lines remain locked by `single-instance`, `tun2`
  and `rtnetlink`/`tun2proxy` respectively).
- Misc (via `derive_more-impl`): `convert_case` 0.10.0 (**MIT**),
  `unicode-xid` 0.2.6 (**MIT OR Apache-2.0**).

## 11. Optional ECMAScript engine (`boa_engine`, DUAL-10-01 §5)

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

## 12. Slint UI framework (`slint`, `slint-build`)

- Source: crates.io, upstream [slint-ui/slint](https://github.com/slint-ui/slint),
  pinned to the latest stable `1.19.1` release in `Cargo.toml` and `Cargo.lock`.
  Product integration and platform build entry points are documented in the
  [Slint crate guide](crates/infiltrator-slint/README.md).
- The upstream crate manifests declare
  `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`.
  The selected distribution terms and accompanying license texts must follow
  Slint's upstream license materials; the Rust crates are fetched at build time
  and are not vendored in this repository.

## 13. Android host tunnelling stack (`tun2proxy`, `tun2`, `tun`, `socks5-impl`)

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
