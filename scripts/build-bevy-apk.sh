#!/usr/bin/env bash
# Legacy Bevy diagnostic smoke only: build an APK whose generated driver
# explicitly selects the demo composition with cargo-apk in userspace (no
# sudo / system package manager). This is not the
# Bevy Android product or release builder; those use the Gradle `bevy` flavor.
# Idempotent: each stage is skipped when its smoke artifact already exists.
#
# Layout under the toolchain root (default "$HOME/android-tools-bevy",
# override with ANDROID_TOOLS_ROOT; nothing here is tracked by the repo):
#   jdk/                                Temurin JDK (pinned build LTS)
#   android/                            Android SDK root
#   android/cmdline-tools/latest/       sdkmanager / avdmanager
#   android/ndk/<version>/              NDK
#   logs/                               emulator + build logs, emulator PID
# The APK driver crate (cdylib exporting android_main) is generated under
# <repo>/target/android-tools/apk-driver — see its Cargo.toml header and the
# [package.metadata.android] rationale in
# crates/infiltrator-bevy-ui/Cargo.toml for the entry-contract citations.
# VALIDATED RUN (BEVY-006 back half, 2026-09-01, userspace toolchain at
# ~/android-tools-bevy, x86_64 API 36 emulator, KVM): L1 aapt badging +
# L2 crash-free launch + L3 screenshot all passed — but against *snapshot*
# drivers (git index state, generated under target/android-tools/apk-driver-
# snapshot{,-x86}) because the working tree was under parallel edit.
# CONTINUATION (same day): the three earlier live-tree attempts in
# logs/apk-build{,2,3}.log died on mid-edit compile errors in the widgets/ui
# crates, never on toolchain. The driver now packs BOTH ABIs as one fat APK:
# aarch64-linux-android is the task's canonical artifact, x86_64-linux-android
# exists solely because the API 36 x86_64 emulator image rejects arm64-only
# APKs (INSTALL_FAILED_NO_MATCHING_ABIS, observed live) and this emulator is
# the only KVM-capable smoke surface. The installer picks the matching ABI.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="${ANDROID_TOOLS_ROOT:-$HOME/android-tools-bevy}"
toolchain_value() {
    python3 "$REPO_ROOT/scripts/android-toolchain.py" get "$1"
}
JAVA_BOOTSTRAP_VERSION="$(toolchain_value java.bootstrap.version)"
JAVA_BOOTSTRAP_DIRECTORY="$(toolchain_value java.bootstrap.directory)"
JAVA_BOOTSTRAP_URL="$(toolchain_value java.bootstrap.url)"
JAVA_BOOTSTRAP_SHA256="$(toolchain_value java.bootstrap.sha256)"
CMDLINE_TOOLS_REVISION="$(toolchain_value android.cmdline.tools.revision)"
SDK_PLATFORM="android-$(toolchain_value android.sdk.platform)"
EMULATOR_API="android-$(toolchain_value android.emulator.api)"
EMULATOR_IMAGE="$(toolchain_value android.emulator.image)"
BUILD_TOOLS="$(toolchain_value android.build.tools)"
ANDROID_MIN_SDK="$(toolchain_value android.min.sdk)"
ANDROID_TARGET_SDK="$(toolchain_value android.target.sdk)"
PINNED_NDK_VERSION="$(toolchain_value android.ndk.version)"
AVD_NAME="bevy-smoke"
DRIVER="$REPO_ROOT/target/android-tools/apk-driver"
DRIVER_PKG="infiltrator-bevy-apk-driver"
identity_value() {
    python3 "$REPO_ROOT/scripts/product_identity.py" --get "$1"
}
PRODUCT_VERSION_NAME="$(identity_value version.name)"
BEVY_APPLICATION_ID="$(identity_value bevy.application_id)"
BEVY_DISPLAY_NAME="$(identity_value bevy.display_name)"
BEVY_ICON_RESOURCE="$(identity_value bevy.icon_resource)"
BEVY_ICON_ASSET="$(identity_value bevy.icon_asset)"
BEVY_APK_NAME="$(identity_value bevy.smoke.apk_name)"
ACTIVITY="$BEVY_APPLICATION_ID/android.app.NativeActivity"
RELEASE_BUILD=0
if [ "${1:-}" = "--release" ] || [ "${RELEASE:-0}" = "1" ]; then
    RELEASE_BUILD=1
    if [ -z "${CARGO_APK_RELEASE_KEYSTORE:-}" ]; then
        printf '[build-bevy-apk] ERROR: CARGO_APK_RELEASE_KEYSTORE is required for release APK signing\n' >&2
        exit 1
    fi
    if [ ! -f "$CARGO_APK_RELEASE_KEYSTORE" ]; then
        printf '[build-bevy-apk] ERROR: release keystore does not exist at CARGO_APK_RELEASE_KEYSTORE\n' >&2
        exit 1
    fi
    if [ -z "${CARGO_APK_RELEASE_KEYSTORE_PASSWORD:-}" ]; then
        printf '[build-bevy-apk] ERROR: CARGO_APK_RELEASE_KEYSTORE_PASSWORD is required for release APK signing\n' >&2
        exit 1
    fi
fi

# Toolchain source.
#   default (0): install a self-contained userspace JDK+SDK+NDK under $ROOT —
#                the validated local path, no sudo.
#   system  (1): reuse JAVA_HOME / ANDROID_HOME / ANDROID_NDK_ROOT provided by
#                the CI setup-java + setup-android + setup-ndk actions, so the
#                Bevy APK shares the exact SDK/NDK the iced Android build
#                already provisions instead of a second ~1.2 GB toolchain.
USE_SYSTEM_TOOLCHAIN="${BEVY_APK_USE_SYSTEM_TOOLCHAIN:-0}"
if [ "$USE_SYSTEM_TOOLCHAIN" = "1" ]; then
    : "${JAVA_HOME:?JAVA_HOME must be set when BEVY_APK_USE_SYSTEM_TOOLCHAIN=1}"
    : "${ANDROID_HOME:?ANDROID_HOME must be set when BEVY_APK_USE_SYSTEM_TOOLCHAIN=1}"
    # setup-ndk exports ANDROID_NDK_HOME; accept either spelling.
    ANDROID_NDK_ROOT="${ANDROID_NDK_ROOT:-${ANDROID_NDK_HOME:-}}"
    : "${ANDROID_NDK_ROOT:?ANDROID_NDK_ROOT (or ANDROID_NDK_HOME) must be set when BEVY_APK_USE_SYSTEM_TOOLCHAIN=1}"
    SDK="$ANDROID_HOME"
    JDK="$JAVA_HOME"
    NDK_VERSION="$(basename "$ANDROID_NDK_ROOT")"
else
    SDK="$ROOT/android"
    JDK="$ROOT/jdk"
    NDK_VERSION="$PINNED_NDK_VERSION"
fi

mkdir -p "$ROOT/dl" "$ROOT/logs"

log() { printf '[build-bevy-apk] %s\n' "$*"; }

# --- 1. Pinned Temurin JDK (userspace mode only) -----------------------------
if [ "$USE_SYSTEM_TOOLCHAIN" != "1" ]; then
    if [ ! -x "$JDK/bin/java" ]; then
        log "installing Temurin JDK $JAVA_BOOTSTRAP_VERSION"
        JDK_ARCHIVE="$ROOT/dl/jdk-$JAVA_BOOTSTRAP_VERSION.tar.gz"
        curl -sL --retry 3 -o "$JDK_ARCHIVE" \
            "$JAVA_BOOTSTRAP_URL"
        printf '%s  %s\n' "$JAVA_BOOTSTRAP_SHA256" "$JDK_ARCHIVE" | sha256sum -c -
        tar xzf "$JDK_ARCHIVE" -C "$ROOT"
        mv "$ROOT/$JAVA_BOOTSTRAP_DIRECTORY" "$JDK"
    else
        log "JDK present"
    fi

    # --- 2. cmdline-tools (userspace mode only) ------------------------------
    if [ ! -x "$SDK/cmdline-tools/latest/bin/sdkmanager" ]; then
        log "installing Android cmdline-tools"
        curl -sL --retry 3 -o "$ROOT/dl/cmdline-tools.zip" \
            "https://dl.google.com/android/repository/commandlinetools-linux-${CMDLINE_TOOLS_REVISION}_latest.zip"
        unzip -q "$ROOT/dl/cmdline-tools.zip" -d "$ROOT/cmdline-tools-tmp"
        mkdir -p "$SDK/cmdline-tools"
        mv "$ROOT/cmdline-tools-tmp/cmdline-tools" "$SDK/cmdline-tools/latest"
        rm -rf "$ROOT/cmdline-tools-tmp"
    else
        log "cmdline-tools present"
    fi
else
    log "system toolchain: SDK=$SDK NDK=$NDK_VERSION JDK=$JDK"
fi

export JAVA_HOME="$JDK"
export ANDROID_HOME="$SDK"
export ANDROID_SDK_ROOT="$SDK"
export PATH="$JDK/bin:$SDK/platform-tools:$SDK/emulator:$PATH"

SDKMANAGER="$SDK/cmdline-tools/latest/bin/sdkmanager"

# --- 3. SDK components -------------------------------------------------------
# sdkmanager package names use ';' separators; the on-disk layout uses '/',
# so probe the mapped path (a literal "$SDK/$SDK_PLATFORM" never
# exists and would re-invoke sdkmanager on every run). `yes |` dies with
# SIGPIPE once sdkmanager stops reading; neutralize that for the pipeline
# only (pipefail would otherwise abort the script after a *successful*
# install).
# CI packaging only needs to *build* the APK, not run it. Setting
# BEVY_APK_SKIP_EMULATOR=1 drops the emulator + system image (~1 GB) and the
# AVD step, which is the dominant install cost on a release runner.
SKIP_EMULATOR="${BEVY_APK_SKIP_EMULATOR:-0}"
sdk_packages=("platform-tools" "platforms;$SDK_PLATFORM" "build-tools;$BUILD_TOOLS" "ndk;$NDK_VERSION")
if [ "$SKIP_EMULATOR" != "1" ]; then
    sdk_packages+=("emulator" "system-images;$EMULATOR_API;$EMULATOR_IMAGE")
fi
missing=""
for pkg in "${sdk_packages[@]}"; do
    [ -e "$SDK/${pkg//;//}" ] || missing="$missing $pkg"
done
if [ -n "$missing" ]; then
    log "installing SDK components:$missing"
    set +o pipefail
    yes | "$SDKMANAGER" --sdk_root="$SDK" --channel=0 --install $missing > "$ROOT/logs/sdkmanager.log" 2>&1
    rc=$?
    set -o pipefail
    [ "$rc" -eq 0 ] || { log "ERROR: sdkmanager failed (rc=$rc)"; exit "$rc"; }
else
    log "SDK components present"
fi
# Userspace mode installs the NDK under $SDK/ndk; system mode already points
# ANDROID_NDK_ROOT at the setup-ndk checkout and must not rewrite it.
if [ "$USE_SYSTEM_TOOLCHAIN" != "1" ]; then
    export ANDROID_NDK_ROOT="$SDK/ndk/$NDK_VERSION"
fi
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_NDK_ROOT}"
if [ "$SKIP_EMULATOR" = "1" ]; then
    python3 "$REPO_ROOT/scripts/android-toolchain.py" check
else
    python3 "$REPO_ROOT/scripts/android-toolchain.py" check --emulator
fi
log "ANDROID_NDK_ROOT=$ANDROID_NDK_ROOT"

# --- 4. AVD ------------------------------------------------------------------
if [ "$SKIP_EMULATOR" = "1" ]; then
    log "skipping AVD (BEVY_APK_SKIP_EMULATOR=1)"
elif [ ! -e "$HOME/.android/avd/$AVD_NAME.avd" ] && [ ! -e "$HOME/.android/avd/$AVD_NAME.ini" ]; then
    log "creating AVD $AVD_NAME"
    "$SDK/cmdline-tools/latest/bin/avdmanager" create avd \
        -n "$AVD_NAME" -k "system-images;$EMULATOR_API;$EMULATOR_IMAGE" -d pixel_5 --force
else
    log "AVD $AVD_NAME present"
fi

# --- 5. cargo-apk ------------------------------------------------------------
CARGO_APK_VERSION=0.10.0
mkdir -p "$ROOT/cargo-tools"
CARGO_APK_INSTALL_ROOT="$(cd "$ROOT/cargo-tools" && pwd)"
CARGO_APK_BIN="$CARGO_APK_INSTALL_ROOT/bin/cargo-apk"
installed_tools="$(cargo install --list --root "$CARGO_APK_INSTALL_ROOT")"
if [ ! -x "$CARGO_APK_BIN" ] || ! grep -Fxq "cargo-apk v$CARGO_APK_VERSION:" <<<"$installed_tools"; then
    cargo install --root "$CARGO_APK_INSTALL_ROOT" --locked --force "cargo-apk@$CARGO_APK_VERSION"
fi

# --- 6. APK driver crate (cdylib + android_main shim) ------------------------
log "generating APK driver crate under target/android-tools/apk-driver"
mkdir -p "$DRIVER/src" "$DRIVER/res"
cp -r "$REPO_ROOT/android/app/src/main/res/"* "$DRIVER/res/"
mkdir -p "$DRIVER/res/drawable"
cp "$REPO_ROOT/$BEVY_ICON_ASSET" "$DRIVER/res/drawable/$BEVY_ICON_RESOURCE.png"
# The Gradle product theme (values/themes.xml) inherits from AppCompat, which a
# cargo-apk build does not provide; the driver uses a framework theme via
# `application.theme`, so the copied theme resource must be dropped or aapt
# fails with "No resource found ... Theme.AppCompat.Light.NoActionBar".
rm -f "$DRIVER/res/values/themes.xml"
cat > "$DRIVER/Cargo.toml" <<'EOF'
# Generated by scripts/build-bevy-apk.sh (BEVY-006 back half). DO NOT EDIT by
# hand, DO NOT track: lives under the untracked target/android-tools/ tree.
# Purpose: the crate's own src/ is not allowed to carry the android entry
# glue in this task split, but android-activity 0.6.1 requires the packaged
# cdylib to export `android_main` (extern "Rust",
# src/native_activity/glue.rs:663) and bevy_winit 0.20.1 requires
# bevy_android::ANDROID_APP to be set before DefaultPlugins (src/lib.rs:123).
# This cdylib driver provides exactly that and calls the real shell's run().
[package]
name = "infiltrator-bevy-apk-driver"
version = "__PRODUCT_VERSION_NAME__"
edition = "2024"
publish = false

[lib]
name = "infiltrator_bevy_apk_driver"
crate-type = ["cdylib"]

[dependencies]
# BANDROID-004/015: this generated smoke driver is an explicit capture build;
# the shipped Android product driver has its own default-features=false
# manifest and consumes the owner IPC surface.
infiltrator-bevy-ui = { path = "../../../crates/infiltrator-bevy-ui", default-features = false, features = ["capture-tools"] }
android-activity = { version = "0.6.1", features = ["native-activity"] }
bevy_android = "=0.20.1"

[package.metadata.android]
package = "__BEVY_APPLICATION_ID__"
apk_name = "__BEVY_APK_NAME__"
# cargo-apk 0.10 renamed the resource-directory key from `res` to `resources`;
# with the old key the dir is silently ignored and aapt cannot resolve the icon.
resources = "res"
# Fat APK: see the header — arm64-v8a is the canonical target, x86_64 keeps
# the API 36 x86_64 emulator image installable for the smoke run.
build_targets = ["aarch64-linux-android", "x86_64-linux-android"]

# BANDROID-019: the mobile product host needs these permissions. cargo-apk can
# only express uses_permission; the VPN <service>/foregroundServiceType and the
# BootReceiver live in the Gradle product manifest
# (android/app/src/main/AndroidManifest.xml) — see android/docs/BEVY_ANDROID_PRODUCT.md.
[[package.metadata.android.uses_permission]]
name = "android.permission.INTERNET"

[[package.metadata.android.uses_permission]]
name = "android.permission.ACCESS_NETWORK_STATE"

[[package.metadata.android.uses_permission]]
name = "android.permission.FOREGROUND_SERVICE"

[[package.metadata.android.uses_permission]]
name = "android.permission.POST_NOTIFICATIONS"

[[package.metadata.android.uses_permission]]
name = "android.permission.RECEIVE_BOOT_COMPLETED"

[[package.metadata.android.uses_permission]]
name = "android.permission.FOREGROUND_SERVICE_SYSTEM_EXEMPTED"

# Keep cargo-apk metadata aligned with the shared Android SDK contract.
[package.metadata.android.sdk]
min_sdk_version = __ANDROID_MIN_SDK__
target_sdk_version = __ANDROID_TARGET_SDK__

[package.metadata.android.application]
label = "__BEVY_DISPLAY_NAME__"
theme = "@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen"
icon = "@drawable/__BEVY_ICON_RESOURCE__"

[workspace]
EOF
sed -i \
    -e "s|__PRODUCT_VERSION_NAME__|$PRODUCT_VERSION_NAME|g" \
    -e "s|__BEVY_APPLICATION_ID__|$BEVY_APPLICATION_ID|g" \
    -e "s|__BEVY_APK_NAME__|$BEVY_APK_NAME|g" \
    -e "s|__BEVY_DISPLAY_NAME__|$BEVY_DISPLAY_NAME|g" \
    -e "s|__BEVY_ICON_RESOURCE__|$BEVY_ICON_RESOURCE|g" \
    -e "s|__ANDROID_MIN_SDK__|$ANDROID_MIN_SDK|g" \
    -e "s|__ANDROID_TARGET_SDK__|$ANDROID_TARGET_SDK|g" \
    "$DRIVER/Cargo.toml"
cat > "$DRIVER/src/lib.rs" <<'EOF'
//! Generated by scripts/build-bevy-apk.sh (BEVY-006 back half). See the
//! Cargo.toml header for why this shim exists.
//!
//! bevy's own mobile example shape: export `android_main` (android-activity
//! native-activity contract), hand the `AndroidApp` to
//! `bevy_android::ANDROID_APP`, then explicitly enter the isolated capture UI.
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    bevy_android::ANDROID_APP
        .set(app)
        .expect("ANDROID_APP must only be set once, by android_main");
    infiltrator_bevy_ui::run_demo();
}
EOF

# --- 7. Build ----------------------------------------------------------------
# No --target here: cargo-apk then honors build_targets (both ABIs) and packs
# one fat APK. With `--target aarch64-linux-android` it packages arm64 only,
# which the x86_64 emulator image refuses to install.
BUILD_FLAGS=""
if [ "$RELEASE_BUILD" = "1" ]; then
    BUILD_FLAGS="--release"
    APK_SUBDIR="release"
else
    APK_SUBDIR="debug"
fi
log "building APK (cargo apk build -p $DRIVER_PKG $BUILD_FLAGS, build_targets from metadata)"
(cd "$DRIVER" && "$CARGO_APK_BIN" apk build -p "$DRIVER_PKG" $BUILD_FLAGS)

APK="$DRIVER/target/$APK_SUBDIR/apk/$BEVY_APK_NAME.apk"
[ -f "$APK" ] || { log "ERROR: APK not found at $APK"; exit 1; }

# --- 8. L1 verification: aapt badging + packaged .so -------------------------
AAPT="$SDK/build-tools/$BUILD_TOOLS/aapt"
log "aapt badging: $APK"
python3 "$REPO_ROOT/scripts/quality/android-product-identity-guard.py" \
    --aapt "$AAPT" --apk "bevy=$APK"
"$AAPT" dump badging "$APK" | grep -E "^package|native-code|launchable-activity|sdkVersion|application-label" | tee "$ROOT/logs/aapt-badging.txt"
"$AAPT" dump xmltree "$APK" AndroidManifest.xml | grep -E "lib_name|NativeActivity|theme" | tee "$ROOT/logs/aapt-manifest.txt"
unzip -l "$APK" | grep -E "\.so" | tee "$ROOT/logs/apk-libs.txt"

# --- 9. L1.5 verification: packaged permissions (BANDROID-019) ---------------
# The generated metadata is the source; this asserts the declaration actually
# landed in the signed APK. Missing any required permission fails the build so a
# silently dropped manifest entry cannot ship.
"$AAPT" dump permissions "$APK" > "$ROOT/logs/aapt-permissions.txt"
required_permissions=(
    android.permission.INTERNET
    android.permission.ACCESS_NETWORK_STATE
    android.permission.FOREGROUND_SERVICE
    android.permission.POST_NOTIFICATIONS
    android.permission.RECEIVE_BOOT_COMPLETED
    android.permission.FOREGROUND_SERVICE_SYSTEM_EXEMPTED
)
missing_permissions=()
for permission in "${required_permissions[@]}"; do
    grep -q "name='$permission'" "$ROOT/logs/aapt-permissions.txt" \
        || missing_permissions+=("$permission")
done
if [ "${#missing_permissions[@]}" -ne 0 ]; then
    log "ERROR: APK missing required permissions: ${missing_permissions[*]}"
    exit 1
fi
log "aapt permissions verified (${#required_permissions[@]} present)"

log "OK: $APK"
log "next: scripts/verify-bevy-apk.sh"
