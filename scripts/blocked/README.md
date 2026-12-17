# Environment-blocked board procedures

> 层级：L3

Every open entry of `todos/CODE_TODO_BLOCKED.md` (the environment-blocked
board) should have an executable procedure. Run the coverage checker below
for the current mapping rather than treating the historical count as proof. This directory
holds one script per blocker class; every script prepares and runs everything
that can run on this machine, separates the environment-dependent step and
prints exactly what remains.

The board stays the single source of truth for the entries themselves. This
document only maps an entry to the command that closes it.

## Result vocabulary and exit codes

| Marker | Meaning |
| --- | --- |
| `OK` | the step ran on this machine and passed |
| `SKIP` | the step is not applicable in the current mode |
| `PENDING` | the step needs the missing environment; it is listed under "remains" |
| `GAP` | a real repository gap another owner must land first; neither a script defect nor environment evidence |
| `FAIL` | a real defect; the script exits non-zero |

| Exit code | Meaning |
| --- | --- |
| `0` | every local step passed; environment legs may still be pending |
| `1` | a real defect was found |
| `2` | the requested mode could not start because its environment is absent |

`--dry-run` never exits `2`: it runs every local step and reports the pending
legs. `--strict` promotes a `GAP` to a failure.

## Procedures

| Script | Purpose |
| --- | --- |
| `scripts/blocked/arm64-device-evidence.sh` | admits each selected NSH/Slint APK separately and collects narrowly scoped physical-device startup observations |
| `scripts/blocked/tag-ci-evidence.sh` | validates the controlled `v*` tag release locally and prints the exact tag and run to request |
| `scripts/blocked/release-keystore-evidence.sh` | validates the release signing wiring without a secret and performs the real signature checks once the secret exists |
| `scripts/blocked/crates-publish-order.sh` | runs the ordered crates.io rehearsal, separates the publish-order gate from a real packaging defect and stops at the first defect |
| `scripts/blocked/foreign-target-evidence.sh` | runs the foreign-target cross-check legs this machine can run and records the rest as explicit environment legs |
| `scripts/blocked/check-blocked-coverage.py` | proves that every board entry has a procedure and that no procedure script is unmapped |
| `scripts/blocked/run-all.sh` | runs the coverage checker and every procedure in dry-run mode |
| `scripts/blocked/publish_chain.py` | the ordered dry-run driver used by `crates-publish-order.sh`; it reuses the repository release guard as the only classifier |
| `scripts/blocked/lib.sh` | the shared result vocabulary, evidence directory handling and exit rules |

All evidence lands in `target/blocked-evidence/<procedure>/` (git-ignored).
The scripts never mutate tracked files. The physical Android collector uses a
new private subdirectory per attempt; live mode changes apps on the test device.

### Running them

```bash
# every procedure in dry-run mode plus the coverage checker
bash scripts/blocked/run-all.sh

# the coverage checker alone
python3 scripts/blocked/check-blocked-coverage.py

# one procedure
bash scripts/blocked/arm64-device-evidence.sh --dry-run
bash scripts/blocked/tag-ci-evidence.sh --dry-run
bash scripts/blocked/release-keystore-evidence.sh --dry-run
bash scripts/blocked/crates-publish-order.sh --dry-run
bash scripts/blocked/foreign-target-evidence.sh --dry-run
```

| Knob | Meaning |
| --- | --- |
| `--dry-run` | run everything that does not need the missing environment |
| `--strict` | promote a repository gap to a failure |
| `--apk` / `--apk-a` / `--apk-b` | one device candidate with an explicit `--flavor`, or the two release candidates |
| `--with-checksums` | also build the `.crate` artifacts of the neutral chain and write the checksum manifest |
| `--skip-cross-check` / `--skip-android-check` | skip the heavy aarch64 cross-check legs |
| `BLOCKED_CARGO_TIMEOUT` | the per-crate timeout of the crates rehearsal (default 1800 s) |
| `BLOCKED_EVIDENCE_ROOT` | where the evidence directory is created (default `target/blocked-evidence`) |

The crates rehearsal and the aarch64 cross-checks call `cargo`, which on a
shared workstation is serialized through the machine's cargo lane. Under
contention from other sessions a single crate can wait for the lane for
minutes; that is a shared-resource condition, not a defect of the procedure.
Raise `BLOCKED_CARGO_TIMEOUT` when the box is busy.

The repository's cargo parallel budget allows one stream to compile at a time,
so the cargo-heavy legs (the crates rehearsal and the two aarch64
cross-checks) are meant to be scheduled when no other stream is building. The
three procedures that do not compile at all — the device, tag and keystore
legs — can run any time.

## Board-to-procedure mapping (historical and open entries)

| Board entry | Script | Command | Evidence produced | Environment still needed |
| --- | --- | --- | --- | --- |
| `BANDROID-041.3.2R.15` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Editor save/cancel/reject observations must be recorded separately. | dedicated physical ARM64 device or historical product evidence |
| `CORE-007.2` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Binder death/rebind and owner readback are not established by startup. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-041.3.3` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Historical Bevy driver closure is not covered by an NSH or Slint ELF. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-002.4` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: WakeLock state during start/cleanup requires separate instrumentation; no device-wide power dump is saved. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-005.1` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Optional sleep/wake/home/relaunch PID/memory samples are not rotation, split-screen or VPN acceptance. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-040.5` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Core/VPN generation after Binder death requires a separate readback. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-040.7` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: NSH and Slint startup receipts do not establish equivalent owner snapshots; historical three-flavor claims remain separate. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-040.8` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Receipt of a secret-safe credential round trip is a separate test. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-042.5c` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Stopped-core same-ABI native validation requires an instrumented action. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-040.4` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Historical Bevy JNI request/response evidence is not covered by the 0.80 products. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-043.4` | `scripts/blocked/arm64-device-evidence.sh` | `bash scripts/blocked/arm64-device-evidence.sh --dry-run`; see dedicated-device steps below | `device-plan.md`: Asynchronous request ID / stale reply observations must be recorded separately. | dedicated physical ARM64 device or historical product evidence |
| `BANDROID-018.2` | `scripts/blocked/tag-ci-evidence.sh` | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` then the printed tag push and `gh run watch --workflow release.yml` | `workflow-inventory.txt`, `existing-runs.txt`, `request.md` and the run URL of the tag run | the controlled `v*` tag push and its runner |
| `BANDROID-019.2` | `scripts/blocked/tag-ci-evidence.sh` | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` then the tag run | the manifest contract guard output (local leg) and the aapt identity output of the tag run, bound to the run id | the tag run |
| `BANDROID-038.2` | `scripts/blocked/tag-ci-evidence.sh` | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` then the tag run | the per-flavor APK SHA-256 of the tag run | the tag run |
| `BANDROID-020.1` | `scripts/blocked/tag-ci-evidence.sh` | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` then the tag run | the toolchain check output of the local leg and of the tag run | the tag run (the CI side of the same check) |
| `BANDROID-024.1` | `scripts/blocked/tag-ci-evidence.sh` | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` then the tag run | the AGP/Kotlin/Gradle/JDK tuple check of the local leg and the Gradle build output of the tag run | the tag run |
| `BANDROID-039.1` | `scripts/blocked/release-keystore-evidence.sh` | `bash scripts/blocked/release-keystore-evidence.sh --dry-run` | `signing-contract.txt` (the four secret names and the fail-closed requirement) | the user keystore and its four CI secrets, plus the release signing config described below |
| `BANDROID-015.2` | `scripts/blocked/release-keystore-evidence.sh` | `RELEASE_KEYSTORE_BASE64=... RELEASE_KEYSTORE_PASSWORD=... RELEASE_KEY_ALIAS=... RELEASE_KEY_PASSWORD=... bash scripts/blocked/release-keystore-evidence.sh --apk-a dist/app-compose-universal-release.apk` | `release-fingerprint.txt`, `signer-digest-A.txt` and the identity/aapt guard output | the keystore and a signed release universal APK |
| `BANDROID-039.2` | `scripts/blocked/release-keystore-evidence.sh` | `RELEASE_KEYSTORE_BASE64=... RELEASE_KEYSTORE_PASSWORD=... RELEASE_KEY_ALIAS=... RELEASE_KEY_PASSWORD=... bash scripts/blocked/release-keystore-evidence.sh --apk-a dist/previous.apk --apk-b dist/current.apk` | `signer-digest-A.txt`, `signer-digest-B.txt` and the fingerprint equality verdict | two signed candidates; the `adb install -r` upgrade leg additionally needs an ARM64 device |
| `PUB-001.3` | `scripts/blocked/crates-publish-order.sh` | `bash scripts/blocked/crates-publish-order.sh --dry-run` | `dry-run.json` with the per-crate status of the ordered rehearsal | the contract crate on crates.io (the rehearsal reports the order gate until then) |
| `PUB-003.2` | `scripts/blocked/crates-publish-order.sh` | `bash scripts/blocked/crates-publish-order.sh --dry-run` | `dry-run.json` with the `ok` status of `lurker-engine-runtime` in the enforced order | the chain published on crates.io |
| `PUB-003.3` | `scripts/blocked/crates-publish-order.sh` | `bash scripts/blocked/crates-publish-order.sh --dry-run` | `dry-run.json` with the `ok` status of `lurker-engine-runtime` | the chain published on crates.io |
| `PUB-006.12` | `scripts/blocked/crates-publish-order.sh` | `bash scripts/blocked/crates-publish-order.sh --dry-run --with-checksums` | `checksums.json` (the SHA-256 manifest of the packaged `.crate` artifacts) and the frozen-baseline count | crates.io credentials, the GPG signing material and the one-shot `1.0.0-rc.1` version freeze |
| `PUB-006.5` | `scripts/blocked/crates-publish-order.sh` | `bash scripts/blocked/crates-publish-order.sh --dry-run --with-checksums` then `bash scripts/neutral-crate-release.sh publish` with the token set | `dry-run.json`, `checksums.json` and the seven crates.io version receipts | the crates.io API token, the `v1.0.0` tag and the docs.rs build links |
| `APPID-001.4` | `scripts/blocked/foreign-target-evidence.sh` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` then the Windows commands of `foreign-legs.md` | `foreign-legs.md` (the validated NSIS template plus the exact Windows build commands) | a Windows target machine for the installer build and the install/uninstall smoke |
| `GAP-2.1` | `scripts/blocked/foreign-target-evidence.sh` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` then the Windows commands of `foreign-legs.md` | `foreign-legs.md` (the install, tray, TUN and uninstall smoke commands) | a Windows target machine |
| `GAP-2.2` | `scripts/blocked/foreign-target-evidence.sh` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` then the macOS commands of `foreign-legs.md` | `foreign-legs.md` (the bundle, DMG, codesign and notarisation commands) plus the deferral guard result | a macOS target machine and the Apple CI deferral decision |
| `GAP-3.1` | `scripts/blocked/foreign-target-evidence.sh` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` then the tag run of the Android leg | `foreign-legs.md` (the Gradle APK build command) and the identity receipt of the tag run | the tag run, or a local full SDK/Gradle environment |
| `GAP-3.2` | `scripts/blocked/foreign-target-evidence.sh` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` then the iOS commands of `foreign-legs.md` | `foreign-legs.md` (the `aarch64-apple-ios` build and the package structure check) | the Apple target unblocking decision and the macOS toolchain |

## The five blocker classes in detail

### ARM64 physical device (`arm64-device-evidence.sh`)

Start with `bash scripts/blocked/arm64-device-evidence.sh --dry-run`. It never
runs adb, even if a device is connected. The source, toolchain and blocked-board
preflights still run. A failure is not a waiver for installing on a phone.

Default `--flavor all` means **both** products from `android.products` (NSH and
Slint). Each needs its own Android ARM64 split or universal APK. Discovery
prefers Release then Debug, ARM64 split before universal within each type.
For an explicit candidate, select exactly one flavor, for example:

```bash
bash scripts/blocked/arm64-device-evidence.sh --dry-run --strict --flavor nsh --apk /path/to/candidate.apk
python3 -B -m unittest discover -s scripts/quality/tests -p test_arm64_device_evidence.py
```

The physical collector checks a private snapshot of **every** selected APK
before using adb: the registered application ID, version and launcher, valid
APK signature, expected native members and matching ELF64 machines. A file
older than HEAD is refused; a more recent mtime is **not** proof of source
provenance. Signature validity does not pin the signer's identity. This is
not the full Debug artifact verifier in `scripts/android/verify-debug-apks.py`.
For package sanity alone, the local helper accepts `--sdk /path/to/sdk --flavor
nsh --apk /path/to/candidate.apk` (`scripts/android/arm64_device_candidate.py`);
this does not bypass the live runner's preflights.
Missing or stale candidates remain gaps in a non-strict dry run, never
permission to install a partial set.

**Live mode installs/replaces and restarts the selected apps.** Use only
approved artifacts on a dedicated, authorized physical test device with
synthetic data. Set `ANDROID_SERIAL` to that device's serial and rerun
without `--dry-run`. Every adb command is bound to that serial. The runner
rejects emulator serials, qemu indicators and any primary ABI other than
`arm64-v8a`. These are transport checks, not hardware attestation.

Each invocation writes a new private `run.*` directory under
`target/blocked-evidence/arm64-device-evidence/`; inspect the path printed
by **this** run. Per-product files record source path and candidate digest,
ELF inspection, install output, the installed base APK digest read from
Package Manager's path, explicit launch result, PID, and PID-scoped logcat
and package memory/service samples. No device-wide logs or power dumps
are saved. Keep raw device diagnostics private.

A complete observation requires an installed digest and a launcher/PID
readback for **every** selected product. An install or readback failure
stops the run, returns nonzero and cannot produce an overall success.
`STATUS: startup-observed` is **not** a board pass, a VPN data-plane test or
rendered UI evidence. Optional `--lifecycle-cycles N` (0–1000) samples
sleep/wake/home/relaunch; rotation and the remaining manual observations
in `device-plan.md` are not collected by this script. Offline regression
tests use synthetic ZIPs, fake SDK binaries and a recording fake adb; they
are evidence of the runner contract only.

At baseline `d6a777e2f2fff13559e2df979c059a387b0a0fa7`, the synthetic NSH
payload passed by name as Slint caused one mock install and an overall
`STATUS: pass`; even a dry run invoked adb once. The same mismatch now fails
before adb. The independent full-board audit at that baseline mapped 13/16
open entries (and flagged extra historical mappings); this collector change
does not close that separate audit or any physical-device leg.

### Controlled tag CI (`tag-ci-evidence.sh`)

Local legs: the CI trigger guard that pins the `v*` tag rule, the release
build target guard, the product identity guard against the exact tag, the
manifest contract guard, the Android toolchain check, the workflow inventory
and the local release rehearsal of the neutral chain.

The script then prints the exact request (in `request.md`): the tag to push,
the `gh workflow run` invocations for the Android, Bevy, parity, neutral
crates and device workflows, and the evidence to archive per board entry from
each job. It reads the existing runs so a second request is never made for a
tag that already ran. It never pushes a tag and never starts a workflow.

### User-held release keystore (`release-keystore-evidence.sh`)

Without a secret the script validates the wiring contract and records it in
`signing-contract.txt`: the four secret names, the Gradle release signing
config and the fail-closed publish job. The private key never enters the
repository, the logs or the evidence directory — a keystore path inside the
repository is rejected and the materialised keystore lives in a private
temporary directory that is removed on exit.

With the secret the script reads the release certificate fingerprint with
`keytool`, reads the signer certificate digest of one or two candidate APKs
with `apksigner`, compares both with the keystore fingerprint and runs the
aapt identity guard on each candidate.

### crates.io publish order (`crates-publish-order.sh`)

The rehearsal runs `cargo publish --dry-run` for the seven neutral crates in
the enforced order. The classifier is the repository's own release guard, so
the two outcomes are never confused:

| Status | Meaning | Effect |
| --- | --- | --- |
| `ok` | the crate packages and verifies | — |
| `order-gate` | a neutral dependency is not on crates.io yet | expected before the chain is published; not a failure |
| `already-published` | crates.io already holds this exact version | expected when the tag is re-run |
| `packaging-failure` | a genuine packaging or verification defect | the run stops at the first one and fails |

The checksum manifest (`checksums.json`) is produced from the `cargo package`
artifacts and reports how many of the seven crates are frozen on the release
candidate baseline. Today only the first crate of the chain can be packaged;
the others are behind the order gate, which is the board's state, not a
defect.

### Foreign target machines (`foreign-target-evidence.sh`)

Local legs: the Apple CI deferral guard, the packaging template validation
(NSIS, DMG, AppImage, deb), the release build target guard, the product
identity guard, the aarch64 desktop cross-check and the aarch64 Android
cross-check.

The foreign legs are written to `foreign-legs.md` with the exact command per
target: the NSIS installer builds and the install/uninstall smoke on Windows,
the bundle, DMG, codesign and notarisation on macOS, the `aarch64-apple-ios`
build and the package structure check for iOS. They are never claimed by this
machine.

## What the local legs already close

No entry of the board can be closed with local work alone: every one of the 29
entries still has an environment leg that only a device, a tag runner, the
user secrets, the crates.io registry or a foreign machine can provide. What
the local work closes are the *sub-legs* of those entries, so that only the
environment leg is left when the environment arrives. The scripts record them,
and the table names them:

| Board entry | Local leg that is already closed | Remaining leg |
| --- | --- | --- |
| `BANDROID-019.2` | the Android manifest contract guard passes for every registered production flavor | the same guard inside the tag run |
| `BANDROID-020.1` | `scripts/android-toolchain.py check` passes with the registered pins (JDK 21.0.13.1+2, Gradle 9.7.1, AGP 9.3.3, Kotlin Gradle Plugin 2.4.21, platform 37.0, Build Tools 36.0.0, command-line tools 23.0, NDK 30.0.16248370, Rust 1.100.1) | the same check inside the tag run |
| `BANDROID-024.1` | the toolchain checker rejects any drift of the AGP/Kotlin/Gradle/JDK tuple | the Gradle build inside the tag run |
| `BANDROID-018.2` | the CI trigger guard proves the expensive workflows only start for a `v*` tag and that the tag job conditions are in place | the tag run itself |
| `BANDROID-038.2` | the identity registry and the product identity guard are green for every registered flavor | the per-APK SHA receipt of the tag run |
| `PUB-001.3` | the publish order is derived from the dependency graph, the chain is acyclic and every crate is publishable and licensed | the registry state: the contract crate is not on crates.io yet |
| `PUB-003.2` | the topology rehearsal is green; only the registry state gates the chain | the registry state |
| `PUB-003.3` | the topology rehearsal is green | the registry state |
| `PUB-006.12` | the checksum manifest of the packageable crate is produced and the frozen-baseline count is reported | the `1.0.0-rc.1` freeze, the GPG material and the credentials |
| `BANDROID-041.3.3` | the current collector can inspect NSH/Slint candidates, not the retired Bevy driver | the historical product cannot be substituted with another flavor |
| `APPID-001.4` | the NSIS template is validated and the exact build commands are recorded | the Windows build and the install smoke |
| `GAP-2.1` | the packaging templates of every desktop product are validated | the Windows install, tray and TUN smoke |
| `GAP-2.2` | the DMG script, the Info.plist and the entitlements are validated | the macOS bundle, signing and notarisation |
| `GAP-3.2` | the Apple CI deferral is proven, so the deferral decision is a recorded fact and not an accident | the unblocking decision and the macOS toolchain |

## Findings the procedures surfaced

These are facts the procedures discovered while validating the board, not
opinions. Each one is reproducible with the command that is given.

| Finding | How to see it | Consequence |
| --- | --- | --- |
| the candidate release tag `v0.50.0` already exists locally and on the remote, and it points at commit `58158da6`, not at HEAD | `bash scripts/blocked/tag-ci-evidence.sh --dry-run` | a receipt bound to the current code needs a tag whose commit is HEAD; the product identity registry pins the release version to `0.50.0`, so that means a version bump in the same commit as the tag, or a deliberate decision to move the existing tag |
| the `release` workflow already ran successfully for that tag | `gh run list --workflow release.yml --branch v0.50.0` | a `C`-level receipt of the tag pipeline exists, but it is bound to the older commit `58158da6`; it does not cover the current code |
| ~~`release-neutral-crates.yml` is not published on the default branch~~ | `gh api repos/:owner/:repo/contents/.github/workflows` | **closed**: `main` was pushed on 2026-10-20 (`58158da6..04f9b44`), so the workflow is on the default branch and a tag push starts it |
| the release build type is signed with the debug key and the release workflow carries no keystore secret | `bash scripts/blocked/release-keystore-evidence.sh --dry-run` | **closed**: the release variant has a dedicated signing config that reads the keystore, the release job fails closed when a secret is missing, and nothing falls back to the debug key |
| the local candidate APK predates HEAD | `bash scripts/blocked/arm64-device-evidence.sh --dry-run` | the APK in the build output is not a valid device candidate for the current code; it must be rebuilt before the device run |
| the local release APK is signed with the debug key and carries version `0.41.0` while the product identity registry says `0.50.0` | `bash scripts/blocked/release-keystore-evidence.sh --dry-run --apk-a android/app/build/outputs/apk/compose/release/app-compose-universal-release.apk` | the aapt identity check rejects it; a release candidate has to be rebuilt before it can be signed and verified |
| the aarch64 Android clippy leg fails on `clippy::missing-const-for-thread-local` in `crates/infiltrator-slint/src/surface/harness.rs` | `bash scripts/blocked/foreign-target-evidence.sh --dry-run` | the Android gate that the ARM64 board entries depend on does not compile clean at the moment; the defect is in a file another workstream is editing, so the procedure reports it as a `FAIL` and exits `1` instead of hiding it |

## Repository gaps another owner must land

These are **not** environment evidence and **not** script defects: they are
local repository changes that must exist before the environment arrives. They
are reported as `GAP` by the scripts and are not edited here, because the
release workflow and the Gradle build are owned by another stream.

| Gap | Where | What has to change |
| --- | --- | --- |
| ~~the release buildType is signed with the debug key~~ | `android/app/build.gradle.kts` | **closed**: the release variant uses a dedicated `release` signing config; the debug key is never used for a release artifact |
| ~~the release workflow carries no keystore secret~~ | `.github/workflows/release.yml` | **closed**: the release job reads the four secrets, fails loudly when one is missing and never falls back to the debug key |
| ~~the release signing config does not exist~~ | `android/app/build.gradle.kts` | **closed**: the signing config reads the keystore path, the store password, the key alias and the key password, and the build fails closed when the material is incomplete |

The three gaps were one change, not three: the release identity is the user's
persistent keystore, the release job materialises it from the base64 secret
into a private directory outside the repository, hands the path to the Gradle
build and removes it when the job ends. A release artifact task without that
material fails the Gradle configuration with the exact list of what is missing,
so an unsigned or debug-signed release can never reach the publish step.

The keystore procedure now reports `gap=0`: what remains is the environment —
the keystore and its four secrets, and the device legs.

## The coverage checker

`scripts/blocked/check-blocked-coverage.py` is the tripwire:

* every open entry of the blocked board must appear in the mapping table
  above;
* every mapped entry must name an existing script and a non-empty command;
* every procedure script in this directory must be mapped by at least one
  entry, so a new script cannot be added without a board entry.

Every procedure script runs the checker as its first step, and
`scripts/blocked/run-all.sh` runs the checker plus every procedure in dry-run
mode. A new blocked entry without a procedure therefore fails the next run of
any procedure.

## Evidence honesty

* A dry run is **not** a device run, **not** a CI run, **not** a signing operation
  and **not** an upload; an existing candidate signature can be verified locally. The dry runs in this directory close only the
  local legs listed in the table above.
* The device procedure refuses an emulator and refuses a non-arm64 device; it
  exits `2` instead of producing an empty report.
* The tag procedure never pushes a tag and never starts a workflow; it prints
  the request and reads the existing runs.
* The keystore procedure never copies a private key into the repository, into
  the logs or into the evidence directory.
* The crates procedure never uploads; the upload stays behind the crates.io
  API token in the publish mode of the repository release guard.
