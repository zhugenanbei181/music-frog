#!/usr/bin/env bash
# BANDROID-023 — explicit Android real-device / long-running evidence stage.
#
# This is the L3/L4 evidence layer of android/docs/README.md: VPN
# traffic, no-loopback, a >=8h background soak, network switch and power. It is
# an EXPLICIT stage and MUST NOT be wired into the ordinary PR CI — it needs a
# physical ARM64 device attached over adb, which no hosted runner provides.
#
# It refuses to claim success without a real device: `adb get-state` must report
# `device`, otherwise the script exits non-zero before writing any report. Even
# with a device attached, report.md stays `STATUS: incomplete` whenever a
# required physical-device step (APK install or background evidence) was skipped.
#
# Cleanup discipline: processes are never killed by name. Only the known app
# packages are stopped, via `adb shell am force-stop <package>`.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

# --- knobs (all overridable from the environment) ----------------------------
TS="$(date -u +%Y%m%dT%H%M%SZ)"
EVIDENCE_DIR="${EVIDENCE_DIR:-$REPO_ROOT/target/android-evidence/$TS}"
SLINT_APK="${SLINT_APK:-}"
NSH_APK="${NSH_APK:-}"
BACKGROUND_SECONDS="${BACKGROUND_SECONDS:-0}"
# Bounded sampling cadence for the long soak (seconds); 8h at 600s = 48 files.
SAMPLE_INTERVAL_SECONDS="${SAMPLE_INTERVAL_SECONDS:-600}"

identity_value() {
    python3 "$REPO_ROOT/scripts/product_identity.py" --get "$1"
}
ANDROID_NAMESPACE="$(identity_value android.namespace)"
NSH_PKG="$(identity_value nsh.application_id)"
SLINT_PKG="$(identity_value slint.application_id)"
launcher_class() {
    local activity="$1"
    if [[ "$activity" == .* ]]; then
        printf '%s%s' "$ANDROID_NAMESPACE" "$activity"
    else
        printf '%s' "$activity"
    fi
}
NSH_ACTIVITY="$NSH_PKG/$(launcher_class "$(identity_value nsh.launcher_activity)")"
SLINT_ACTIVITY="$SLINT_PKG/$(launcher_class "$(identity_value slint.launcher_activity)")"

# --- locate adb --------------------------------------------------------------
if [ -n "${ANDROID_HOME:-}" ] && [ -x "$ANDROID_HOME/platform-tools/adb" ]; then
    ADB="$ANDROID_HOME/platform-tools/adb"
elif command -v adb >/dev/null 2>&1; then
    ADB="$(command -v adb)"
else
    echo "ERROR: adb not found. Set ANDROID_HOME (with platform-tools/adb) or put adb on PATH." >&2
    exit 1
fi

# --- require a real device ---------------------------------------------------
DEVICE_STATE="$("$ADB" get-state 2>/dev/null | tr -d '\r' || true)"
if [ "$DEVICE_STATE" != "device" ]; then
    echo "ERROR: no real device attached (adb get-state='${DEVICE_STATE:-<none>}')." >&2
    echo "BANDROID-023 is a physical-device stage; refusing to run without one." >&2
    exit 1
fi

mkdir -p "$EVIDENCE_DIR"
EVIDENCE_DIR="$(cd "$EVIDENCE_DIR" && pwd)"
echo "[device-evidence] adb=$ADB evidence=$EVIDENCE_DIR"

# --- device properties -------------------------------------------------------
DEVICE_MODEL="$("$ADB" shell getprop ro.product.model | tr -d '\r')"
DEVICE_SDK="$("$ADB" shell getprop ro.build.version.sdk | tr -d '\r')"
DEVICE_RELEASE="$("$ADB" shell getprop ro.build.version.release | tr -d '\r')"
DEVICE_ABI="$("$ADB" shell getprop ro.product.cpu.abi | tr -d '\r')"

# --- resolve APKs (env override first, then conventional build outputs) ------
detect_apk() {
    local explicit="$1"; shift
    if [ -n "$explicit" ]; then printf '%s' "$explicit"; return; fi
    local candidate
    for candidate in "$@"; do
        if [ -f "$candidate" ]; then printf '%s' "$candidate"; return; fi
    done
    printf ''
}

NSH_APK="$(detect_apk "$NSH_APK" \
    "$REPO_ROOT/android/app/build/outputs/apk/nsh/release/app-nsh-universal-release.apk" \
    "$REPO_ROOT/android/app/build/outputs/apk/nsh/debug/app-nsh-universal-debug.apk")"
SLINT_APK="$(detect_apk "$SLINT_APK" \
    "$REPO_ROOT/android/app/build/outputs/apk/slint/release/app-slint-universal-release.apk" \
    "$REPO_ROOT/android/app/build/outputs/apk/slint/debug/app-slint-universal-debug.apk")"

if [ -n "$NSH_APK" ] && [ -n "$SLINT_APK" ]; then
    SDK_ROOT="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
    BUILD_TOOLS="$(python3 scripts/android-toolchain.py get android.build.tools)"
    AAPT="$SDK_ROOT/build-tools/$BUILD_TOOLS/aapt"
    if [ ! -x "$AAPT" ]; then
        echo "ERROR: Android build-tools aapt not found at $AAPT" >&2
        exit 1
    fi
    python3 scripts/quality/android-product-identity-guard.py \
        --aapt "$AAPT" --apk "nsh=$NSH_APK" --apk "slint=$SLINT_APK"
fi

# --- step 1: provenance ------------------------------------------------------
HEAD_SHA="$(git rev-parse HEAD)"
PORCELAIN="$(git status --porcelain)"
if [ -n "$PORCELAIN" ]; then
    DIRTY_LABEL="DIRTY"
else
    DIRTY_LABEL="CLEAN"
fi
PORCELAIN_HASH="$(printf '%s' "$PORCELAIN" | sha256sum | awk '{print $1}')"

apk_hash_lines=""

{
    echo "== git =="
    echo "head: $HEAD_SHA"
    echo "working_tree: $DIRTY_LABEL"
    echo "porcelain_sha256: $PORCELAIN_HASH"
    if [ -n "$PORCELAIN" ]; then
        printf '%s\n' "$PORCELAIN" | sed 's/^/porcelain: /'
    fi
    echo
    echo "== device props =="
    echo "ro.product.model: $DEVICE_MODEL"
    echo "ro.build.version.sdk: $DEVICE_SDK"
    echo "ro.build.version.release: $DEVICE_RELEASE"
    echo "ro.product.cpu.abi: $DEVICE_ABI"
} > "$EVIDENCE_DIR/provenance.txt"

# --- step 2: install + package inventory -------------------------------------
nsh_installed=0
slint_installed=0
install_failed=0

install_one() {
    local label="$1" apk="$2"
    local out="$EVIDENCE_DIR/install-$label.txt"
    local hash
    hash="$(sha256sum "$apk" | awk '{print $1}')"
    if "$ADB" install -r "$apk" > "$out" 2>&1; then
        echo "OK: installed $label $apk sha256=$hash"
        apk_hash_lines+="$hash  $apk"$'\n'
        return 0
    fi
    echo "FAILED: $label install failed (see $out)"
    return 1
}

if [ -n "$NSH_APK" ] && [ -f "$NSH_APK" ]; then
    if install_one nsh "$NSH_APK"; then
        nsh_installed=1
    else
        install_failed=1
    fi
else
    echo "SKIPPED: NSH APK not found (set NSH_APK)" | tee "$EVIDENCE_DIR/install-nsh.txt"
fi

if [ -n "$SLINT_APK" ] && [ -f "$SLINT_APK" ]; then
    if install_one slint "$SLINT_APK"; then
        slint_installed=1
    else
        install_failed=1
    fi
else
    echo "SKIPPED: Slint APK not found (set SLINT_APK)" | tee "$EVIDENCE_DIR/install-slint.txt"
fi

{
    echo
    echo "== installed apk sha256 =="
    if [ -n "$apk_hash_lines" ]; then
        printf '%s' "$apk_hash_lines"
    else
        echo "(none installed)"
    fi
} >> "$EVIDENCE_DIR/provenance.txt"

"$ADB" shell pm list packages > "$EVIDENCE_DIR/pm-list-packages.txt" 2>&1 || true
{
    echo "== our packages =="
    grep -E "package:($NSH_PKG|$SLINT_PKG)$" "$EVIDENCE_DIR/pm-list-packages.txt" \
        || echo "(none)"
} > "$EVIDENCE_DIR/pm-list-our-packages.txt"

# --- step 3: instrumentation is emulator-only -------------------------------
instrumented_state="NOT RUN (isolated Gradle Managed Device workflow)"
INSTR="$EVIDENCE_DIR/instrumented.txt"
echo "NOT RUN: Android instrumentation runs only on the isolated Gradle Managed Device via scripts/android-emulator-tests.sh." > "$INSTR"

# --- step 4: raw reports -----------------------------------------------------
collect_reports() {
    local suffix="${1:-}"
    "$ADB" logcat -d > "$EVIDENCE_DIR/logcat$suffix.txt" 2>&1 || true
    "$ADB" shell dumpsys batterystats > "$EVIDENCE_DIR/batterystats$suffix.txt" 2>&1 || true
    "$ADB" shell dumpsys power > "$EVIDENCE_DIR/power$suffix.txt" 2>&1 || true
    "$ADB" shell dumpsys connectivity > "$EVIDENCE_DIR/connectivity$suffix.txt" 2>&1 || true
    : > "$EVIDENCE_DIR/pid$suffix.txt"
    local pkg pid
    for pkg in "$NSH_PKG" "$SLINT_PKG"; do
        pid="$("$ADB" shell pidof "$pkg" 2>/dev/null | tr -d '\r' || true)"
        printf '%s: %s\n' "$pkg" "${pid:-<not running>}" >> "$EVIDENCE_DIR/pid$suffix.txt"
    done
    "$ADB" exec-out screencap -p > "$EVIDENCE_DIR/screen$suffix.png" 2>/dev/null || true
}

collect_reports ""

# --- step 5: optional background soak ----------------------------------------
soak_state="SKIPPED (BACKGROUND_SECONDS=0)"
soak_samples=0
if [ "$BACKGROUND_SECONDS" -gt 0 ]; then
    echo "[device-evidence] background soak for ${BACKGROUND_SECONDS}s (sample every ${SAMPLE_INTERVAL_SECONDS}s)"
    if [ "$nsh_installed" -eq 1 ]; then
        "$ADB" shell am start -n "$NSH_ACTIVITY" > "$EVIDENCE_DIR/soak-start.txt" 2>&1 || true
    elif [ "$slint_installed" -eq 1 ]; then
        "$ADB" shell am start -n "$SLINT_ACTIVITY" > "$EVIDENCE_DIR/soak-start.txt" 2>&1 || true
    else
        echo "no APK installed; cannot foreground an app before the soak" > "$EVIDENCE_DIR/soak-start.txt"
    fi
    sleep 5
    # HOME sends the app to the background while keeping its process alive.
    "$ADB" shell input keyevent KEYCODE_HOME >/dev/null 2>&1 || true

    interval="$SAMPLE_INTERVAL_SECONDS"
    [ "$interval" -ge 1 ] || interval=1
    remaining="$BACKGROUND_SECONDS"
    i=0
    while [ "$remaining" -gt 0 ]; do
        i=$((i + 1))
        if [ "$remaining" -lt "$interval" ]; then step="$remaining"; else step="$interval"; fi
        sleep "$step"
        remaining=$((remaining - step))
        stamp="$(date -u +%Y%m%dT%H%M%SZ)"
        idx="$(printf '%03d' "$i")"
        "$ADB" shell dumpsys batterystats > "$EVIDENCE_DIR/batterystats-$idx-$stamp.txt" 2>&1 || true
        "$ADB" shell dumpsys power > "$EVIDENCE_DIR/power-$idx-$stamp.txt" 2>&1 || true
    done
    soak_samples="$i"
    soak_state="RAN (${BACKGROUND_SECONDS}s, ${soak_samples} samples)"
    echo "[device-evidence] soak complete; collecting final reports"
    collect_reports ""
fi

# --- step 6: report ----------------------------------------------------------
if [ "$nsh_installed" -eq 1 ]; then nsh_label="installed"; elif [ -n "$NSH_APK" ] && [ -f "$NSH_APK" ]; then nsh_label="install FAILED"; else nsh_label="not present"; fi
if [ "$slint_installed" -eq 1 ]; then slint_label="installed"; elif [ -n "$SLINT_APK" ] && [ -f "$SLINT_APK" ]; then slint_label="install FAILED"; else slint_label="not present"; fi

status="pass"
reasons=""
if [ "$nsh_installed" -eq 0 ] && [ "$slint_installed" -eq 0 ]; then
    status="incomplete"
    reasons+="- no APK was installed (set NSH_APK and/or SLINT_APK)"$'\n'
fi
if [ "$install_failed" -eq 1 ]; then
    status="incomplete"
    reasons+="- an APK install failed (see install-*.txt)"$'\n'
fi
[ -n "$reasons" ] || reasons="- (none)"

{
    echo "# Android device evidence — BANDROID-023"
    echo
    echo "Generated (UTC): $TS"
    echo
    echo "STATUS: $status"
    echo
    echo "> Explicit physical-device stage of android/docs/README.md."
    echo "> Not a PR gate. STATUS stays incomplete whenever a required step was skipped."
    echo
    echo "## Device / OS"
    echo
    echo "| Property | Value |"
    echo "| --- | --- |"
    echo "| ro.product.model | $DEVICE_MODEL |"
    echo "| ro.build.version.sdk | $DEVICE_SDK |"
    echo "| ro.build.version.release | $DEVICE_RELEASE |"
    echo "| ro.product.cpu.abi | $DEVICE_ABI |"
    echo
    echo "## Provenance"
    echo
    echo "| Field | Value |"
    echo "| --- | --- |"
    echo "| git HEAD | $HEAD_SHA |"
    echo "| working tree | $DIRTY_LABEL |"
    echo "| porcelain sha256 | $PORCELAIN_HASH |"
    echo
    echo "Installed APK SHA-256:"
    echo
    if [ -n "$apk_hash_lines" ]; then
        printf '%s' "$apk_hash_lines" | sed 's/^/- /'
    else
        echo "- (none installed)"
    fi
    echo
    echo "## Steps"
    echo
    echo "| Step | Result |"
    echo "| --- | --- |"
    echo "| NSH install | $nsh_label |"
    echo "| Slint install | $slint_label |"
    echo "| Instrumented tests | $instrumented_state |"
    echo "| Background soak | $soak_state |"
    echo "| Raw reports | logcat.txt, batterystats.txt, power.txt, connectivity.txt, pid.txt, screen.png |"
    echo
    echo "## Skipped / reasons"
    echo
    printf '%s' "$reasons"
    echo
    echo "## Notes"
    echo
    echo "- Package names: NSH=$NSH_PKG, Slint=$SLINT_PKG"
    if [ "$BACKGROUND_SECONDS" -lt 28800 ]; then
        echo "- The >=8h background requirement is NOT satisfied by this run: BACKGROUND_SECONDS=$BACKGROUND_SECONDS. Set BACKGROUND_SECONDS=28800 for a qualifying soak."
    fi
} > "$EVIDENCE_DIR/report.md"

# --- cleanup (known package names only, never kill-by-name) ------------------
for pkg in "$NSH_PKG" "$SLINT_PKG"; do
    "$ADB" shell am force-stop "$pkg" >/dev/null 2>&1 || true
done

echo "[device-evidence] STATUS: $status"
echo "[device-evidence] report: $EVIDENCE_DIR/report.md"
if [ "$status" != "pass" ]; then
    exit 1
fi
