#!/usr/bin/env bash
# BANDROID-018: L0/L1 Android gate — compile every Android-only surface for both
# shipped ABIs (aarch64 + x86_64) and lint the canonical aarch64 ABI.
#
# L0 = compiles (cargo check), L1 = lint-clean (clippy -D warnings). This is a
# *host-side* gate only: it does NOT build an APK, does NOT launch an emulator
# and does NOT replace real-device / emulator evidence (aapt badging, crash-free
# launch, screenshots). Those remain owned by the packaging + device matrices.
#
# Wired into CI by .github/workflows/android.yml and runnable locally from
# anywhere: ./scripts/android-check.sh
#
# Requires: Rust (rustup) with the aarch64-linux-android and x86_64-linux-android
# targets, Android SDK/JDK, plus the NDK for anything that links.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

echo "[android-check] repo root: $REPO_ROOT"

python3 scripts/android-toolchain.py check
python3 scripts/quality/android-product-identity-guard.py
python3 scripts/quality/android-mihomo-assets-guard.py

if [ -z "${JAVA_HOME:-}" ] && [ -d "$HOME/android-tools-bevy/jdk" ]; then
    export JAVA_HOME="$HOME/android-tools-bevy/jdk"
    export PATH="$JAVA_HOME/bin:$PATH"
fi

# Locate NDK toolchain if available
find_ndk() {
    local expected_ndk; expected_ndk="$(python3 scripts/android-toolchain.py get android.ndk.version)"
    local ndk_candidate
    for ndk_candidate in "${ANDROID_NDK_HOME:-}" "${ANDROID_NDK_ROOT:-}"; do
        if [ -n "$ndk_candidate" ] && [ -d "$ndk_candidate" ]; then
            [ "$(basename "$ndk_candidate")" = "$expected_ndk" ] || return 1
            echo "$ndk_candidate"; return 0
        fi
    done
    local props="$REPO_ROOT/android/local.properties"
    if [ -f "$props" ]; then
        local prop; prop="$(grep -E '^ndk\.dir=' "$props" | cut -d= -f2- | tr -d '\r' || true)"
        if [ -n "$prop" ] && [ -d "$prop" ] && [ "$(basename "$prop")" = "$expected_ndk" ]; then
            echo "$prop"; return 0
        fi
    fi
    for ndk_candidate in "${ANDROID_SDK_ROOT:-}" "${ANDROID_HOME:-}"; do
        if [ -n "$ndk_candidate" ] && [ -d "$ndk_candidate/ndk/$expected_ndk" ]; then
            echo "$ndk_candidate/ndk/$expected_ndk"; return 0
        fi
    done
    return 1
}

if NDK_DIR="$(find_ndk 2>/dev/null)"; then
    TOOLCHAIN_BIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"
    if [ ! -d "$TOOLCHAIN_BIN" ]; then
        TOOLCHAIN_BIN="$(ls -d "$NDK_DIR"/toolchains/llvm/prebuilt/*/bin 2>/dev/null | head -1 || true)"
    fi
    if [ -d "$TOOLCHAIN_BIN" ]; then
        export PATH="$TOOLCHAIN_BIN:$PATH"
        export CC_aarch64_linux_android="$TOOLCHAIN_BIN/aarch64-linux-android21-clang"
        export CC_x86_64_linux_android="$TOOLCHAIN_BIN/x86_64-linux-android21-clang"
        export AR_aarch64_linux_android="$TOOLCHAIN_BIN/llvm-ar"
        export AR_x86_64_linux_android="$TOOLCHAIN_BIN/llvm-ar"
        echo "[android-check] using NDK toolchain: $TOOLCHAIN_BIN"
    fi
fi

# ---------------------------------------------------------------------------
# L0/L1: build both UIs separately; they each provide the native entry point.
for target in aarch64-linux-android x86_64-linux-android; do
  cargo check --locked -p infiltrator-android --target "$target"
  for ui in nsh-ui slint-ui; do
    cargo check --locked -p infiltrator-android --features "$ui" --target "$target"
  done
done
cargo clippy --locked -p infiltrator-android --target aarch64-linux-android -- -D warnings
for ui in nsh-ui slint-ui; do
  cargo clippy --locked -p infiltrator-android --features "$ui" --target aarch64-linux-android -- -D warnings
done

# ---------------------------------------------------------------------------
# BANDROID-044.5: the Android static analysis quality gates. The gate runs the
# architecture red-line guard, the Kotlin file budget, ktlint, Detekt and the
# Android Lint tasks of the NSH and Slint Debug variants. It is a
# real gate: no baseline file, no per-file suppression, no raised threshold.
# ---------------------------------------------------------------------------
echo "[android-check] Android static analysis quality gates"
bash scripts/quality/android-quality-gates.sh

echo "[android-check] OK"
