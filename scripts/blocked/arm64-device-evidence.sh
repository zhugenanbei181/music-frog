#!/usr/bin/env bash
# Offline candidate admission, followed by optional physical-device startup
# observations. Neither a dry run nor a running process closes a board entry.
set -euo pipefail
umask 077
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/blocked/lib.sh
. "$SCRIPT_DIR/lib.sh"
BLOCKED_SCRIPT="arm64-device-evidence"

usage() {
    cat <<'HELP'
usage: bash scripts/blocked/arm64-device-evidence.sh [--dry-run] [--strict]
        [--flavor nsh|slint|all] [--apk PATH] [--lifecycle-cycles 0..1000]

Default: discover a separate ARM64 split or universal APK per registered flavor.
--apk requires one explicit flavor. All selected candidates must pass before adb.
--dry-run never calls adb. A live run requires ANDROID_SERIAL for a dedicated,
authorized physical arm64-v8a test device; it installs and restarts the selected
products. Optional sleep/wake/home/relaunch sampling does not test rotation/VPN.
HELP
}

usage_error() { printf '%s\n' "$1" >&2; usage >&2; exit 2; }
env_required() { printf 'environment required: %s\n' "$1" >&2; exit 2; }
DRY_RUN=0
APK=""
FLAVOR=all
CYCLES=0
while [ "$#" -gt 0 ]; do
    case "$1" in
        --dry-run) DRY_RUN=1 ;;
        --strict) BLOCKED_STRICT=1 ;;
        --help|-h) usage; exit 0 ;;
        --flavor|--apk|--lifecycle-cycles)
            [[ -n "${2-}" && "$2" != --* ]] || usage_error "missing value for $1"
            case "$1" in
                --flavor) FLAVOR="$2" ;;
                --apk) APK="$2" ;;
                --lifecycle-cycles) CYCLES="$2" ;;
            esac
            shift ;;
        *) usage_error "unknown argument: $1" ;;
    esac
    shift
done
[[ "$CYCLES" =~ ^(0|[1-9][0-9]{0,2}|1000)$ ]] || usage_error "invalid --lifecycle-cycles: expected 0..1000"
[[ -z "$APK" || "$FLAVOR" != all ]] || usage_error "--apk requires one explicit --flavor"
# Resolve relative --apk against the caller, not against the repository root.
if [[ -n "$APK" && "$APK" != /* ]]; then APK="$PWD/$APK"; fi
cd "$REPO_ROOT"
REGISTERED="$(blocked_identity android.products)"
IFS=, read -r -a PRODUCTS <<< "$REGISTERED"
(( ${#PRODUCTS[@]} > 0 )) || usage_error "empty Android product registry"
for product in "${PRODUCTS[@]}"; do
    [[ "$product" =~ ^[a-z][a-z0-9_-]*$ ]] || usage_error "invalid Android product registry"
done
if [[ "$FLAVOR" == all ]]; then
    SELECTED=("${PRODUCTS[@]}")
else
    SELECTED=()
    for product in "${PRODUCTS[@]}"; do
        if [[ "$product" == "$FLAVOR" ]]; then SELECTED+=("$product"); fi
    done
    [[ ${#SELECTED[@]} -eq 1 ]] || usage_error "unknown Android flavor: $FLAVOR"
fi

blocked_evidence_dir "$BLOCKED_SCRIPT" >/dev/null
# A refused or dry run must never inherit an earlier live report.
EVIDENCE="$(mktemp -d "$BLOCKED_EVIDENCE_DIR/run.XXXXXXXX")"
BLOCKED_EVIDENCE_DIR="$EVIDENCE"
STAGE="$(mktemp -d "$EVIDENCE/candidates.XXXXXXXX")"
trap 'rm -f -- "$STAGE/"*.apk; rmdir -- "$STAGE"' EXIT
HEAD_SHA="$(git rev-parse HEAD)"
HEAD_TIME="$(git log -1 --format=%ct HEAD)"
ANDROID_NAMESPACE="$(blocked_identity android.namespace)"
declare -A HASHES PACKAGES ACTIVITIES
blocked_step "local source and toolchain preflight"
blocked_coverage_preflight || true
blocked_run "android-toolchain.py check" python3 scripts/android-toolchain.py check || true
blocked_run "android-product-identity-guard.py" python3 scripts/quality/android-product-identity-guard.py || true
blocked_run "android-manifest-contract-guard.py" python3 scripts/quality/android-manifest-contract-guard.py || true

discover() {
    local f="$1" variant abi path
    for variant in release debug; do
        for abi in arm64-v8a universal; do
            path="android/app/build/outputs/apk/$f/$variant/app-$f-$abi-$variant.apk"
            if [[ -f "$path" ]]; then printf '%s\n' "$path"; return 0; fi
        done
    done
    return 1
}
blocked_step "admit a separate package for every selected product"
SDK="$(blocked_android_sdk_root || true)"
for f in "${SELECTED[@]}"; do
    path="$APK"
    if [[ -z "$path" ]]; then path="$(discover "$f" || true)"; fi
    if [[ -z "$path" ]]; then
        blocked_gap "$f: no ARM64 candidate; build :app:assemble${f^}Debug or Release"
        continue
    elif [[ ! -f "$path" ]]; then
        blocked_fail "$f: --apk does not exist: $path"
        continue
    fi
    dir="$EVIDENCE/$f"
    mkdir -p "$dir"
    # Validate and install the very same private bytes, not a filename that a
    # concurrent build can replace between inspection and adb install.
    candidate="$STAGE/$f.apk"
    cp --preserve=timestamps -- "$path" "$candidate"
    chmod 400 "$candidate"
    digest="$(sha256sum "$candidate" | cut -d ' ' -f1)"
    mtime="$(stat -c %Y "$candidate")"
    printf 'flavor=%s\napk=%s\napk_sha256=%s\napk_mtime=%s\ngit_head=%s\n' \
        "$f" "$path" "$digest" "$mtime" "$HEAD_SHA" > "$dir/candidate-apk.txt"
    if (( mtime < HEAD_TIME )); then
        blocked_gap "$f: candidate predates HEAD; rebuild before a device run"
        continue
    fi
    if [[ -z "$SDK" ]]; then
        blocked_pending "$f: install pinned SDK Build Tools to inspect the packaged candidate"
        continue
    fi
    if ! python3 scripts/android/arm64_device_candidate.py --apk "$candidate" --flavor "$f" --sdk "$SDK" \
            > "$dir/elf-boundary.txt" 2> "$dir/candidate-errors.txt"; then
        cat "$dir/candidate-errors.txt" >&2
        blocked_fail "$f: candidate identity/signature/native checks failed"
        continue
    fi
    pkg="$(blocked_identity "$f.application_id")"
    activity="$(blocked_identity "$f.launcher_activity")"
    if [[ "$activity" == .* ]]; then activity="$ANDROID_NAMESPACE$activity"; fi
    PACKAGES[$f]="$pkg"
    ACTIVITIES[$f]="$activity"
    HASHES[$f]="$digest"
    blocked_ok "$f: admitted $pkg ($activity) sha256=$digest"
done

cat > "$EVIDENCE/device-plan.md" <<'PLAN'
# ARM64 device plan
The automatic leg admits each selected product separately, installs its exact
snapshot, checks the installed base APK SHA-256, and reads back launch status
and a main process ID. These are startup observations only.

The following require separate controlled device observations (never populated
by a startup or dry run):
- BANDROID-041.3.2R.15: editor encode/reject/cancel/save.
- CORE-007.2 / BANDROID-040.5: Binder death/rebind and owner generation.
- BANDROID-041.3.3 / BANDROID-040.4: historical Bevy driver/JNI requirements
  are not NSH evidence and cannot be closed by this 0.80 collector.
- BANDROID-002.4 / BANDROID-005.1: bounded WakeLock and full lifecycle/rotation;
  optional key-event samples cover only sleep/wake/home/relaunch.
- BANDROID-040.7: each product's owner-authored snapshot (not its process ID).
- BANDROID-040.8 / BANDROID-042.5c / BANDROID-043.4: secret-safe credential
  handling, native validation and asynchronous owner responses, respectively.
PLAN

if [[ "$DRY_RUN" == 1 ]]; then
    blocked_pending "dry run: no adb command issued; all physical observations remain open"
    blocked_finish
    exit $?
fi
if (( BLOCKED_FAILURES )); then blocked_finish; exit 1; fi
for f in "${SELECTED[@]}"; do
    [[ -n "${HASHES[$f]-}" ]] || env_required "$f: no admitted candidate; nothing installed"
done

serial="${ANDROID_SERIAL:-}"
[[ -n "$serial" && "$serial" != unknown && "$serial" != emulator-* && "$serial" != -* ]] \
    || env_required "set ANDROID_SERIAL to the intended physical test device (never an emulator)"
if command -v adb >/dev/null 2>&1; then adb_bin="$(command -v adb)"
elif [[ -x "$SDK/platform-tools/adb" ]]; then adb_bin="$SDK/platform-tools/adb"
else env_required "adb (Android platform-tools) is not installed"; fi
adb_target() { "$adb_bin" -s "$serial" "$@"; }
read_device() { adb_target "$@" | tr -d '\r'; }
[[ "$(read_device get-serialno)" == "$serial" && "$(read_device get-state)" == device ]] \
    || env_required "the selected adb device is not available"
for prop in ro.kernel.qemu ro.boot.qemu; do
    value="$(read_device shell getprop "$prop")" || env_required "cannot read $prop"
    [[ -z "$value" || "$value" == 0 ]] || env_required "selected transport reports $prop=$value"
done
[[ "$(read_device shell getprop ro.product.cpu.abi)" == arm64-v8a ]] || env_required "not an arm64-v8a device"
MODEL="$(read_device shell getprop ro.product.model)" || env_required "device model unavailable"
API="$(read_device shell getprop ro.build.version.sdk)" || env_required "Android API unavailable"
RELEASE="$(read_device shell getprop ro.build.version.release)" || env_required "Android release unavailable"
FINGERPRINT="$(read_device shell getprop ro.build.fingerprint)" || env_required "build fingerprint unavailable"
[[ -n "$MODEL" && -n "$API" && -n "$RELEASE" && -n "$FINGERPRINT" ]] || env_required "incomplete device identity"

start_and_wait() {
    local component="$1" result
    result="$(read_device shell am start -W -n "$component")" || return 1
    printf '%s\n' "$result"
    grep -Fxq 'Status: ok' <<< "$result" && grep -Fxq "Activity: $component" <<< "$result"
}
observe() {
    local f="$1" pkg="${PACKAGES[$1]}" component="${PACKAGES[$1]}/${ACTIVITIES[$1]}"
    local dir="$EVIDENCE/$f" remote installed pid cycle key
    if ! adb_target install -r "$STAGE/$f.apk" > "$dir/install.txt" 2>&1; then return 1; fi
    tr -d '\r' < "$dir/install.txt" | grep -Fx 'Success' >/dev/null || return 1
    remote="$(read_device shell pm path "$pkg")" || return 1
    # Only accept one installed, standalone base APK. Reject multiple paths and
    # shell metacharacters before passing the remote path to adb shell.
    [[ "$remote" =~ ^package:(/(data/app|mnt/expand)/[a-zA-Z0-9_./+=~-]+/base\.apk)$ ]] || return 1
    installed="$(read_device shell toybox sha256sum "${BASH_REMATCH[1]}")" || return 1
    [[ "${installed%% *}" == "${HASHES[$f]}" ]] || return 1
    {
        printf 'package=%s\ninstalled_sha256=%s\n' "$pkg" "${installed%% *}"
        adb_target shell am force-stop "$pkg" || return 1
        start_and_wait "$component" > "$dir/launch.txt" || return 1
        pid="$(read_device shell pidof "$pkg")" || return 1
        [[ "$pid" =~ ^[1-9][0-9]*$ ]] || return 1
        printf 'pid=%s\n' "$pid"
        adb_target shell dumpsys activity services "$pkg" || return 1
    } > "$dir/session-readback.txt" 2>&1
    # Never save device-wide logcat or power dumps. PID-scoped logs are a
    # diagnostic sample, not proof of a complete VPN or lifecycle run.
    adb_target logcat -d -t 200 "--pid=$pid" > "$dir/logcat.txt" 2>&1 || return 1
    adb_target shell dumpsys meminfo "$pkg" > "$dir/meminfo.txt" 2>&1 || return 1
    if (( CYCLES > 0 )); then
        for ((cycle=1; cycle<=CYCLES; cycle++)); do
            for key in KEYCODE_SLEEP KEYCODE_WAKEUP KEYCODE_HOME; do
                adb_target shell input keyevent "$key" || return 1
            done
            start_and_wait "$component" || return 1
            pid="$(read_device shell pidof "$pkg")" || return 1
            [[ "$pid" =~ ^[1-9][0-9]*$ ]] || return 1
            printf 'cycle=%s pid=%s\n' "$cycle" "$pid"
            adb_target shell dumpsys meminfo "$pkg" || return 1
        done > "$dir/lifecycle-cycles.txt" 2>&1
    fi
}
blocked_step "physical startup observations"
STATUS="startup-observed"
for f in "${SELECTED[@]}"; do
    if observe "$f"; then
        blocked_ok "$f: installed payload matched, explicit launcher started and PID read back"
    else
        blocked_fail "$f: install, readback or sampling failed; stopping (see per-product files)"
        STATUS=incomplete
        break
    fi
done
{
    printf '# ARM64 startup observations\n\nSTATUS: %s\n\n' "$STATUS"
    printf 'HEAD: %s\nDevice: %s; API %s, Android %s, arm64-v8a; fingerprint: %s\n\n' \
        "$HEAD_SHA" "$MODEL" "$API" "$RELEASE" "$FINGERPRINT"
    for f in "${SELECTED[@]}"; do printf '%s candidate: %s %s\n' "$f" "${PACKAGES[$f]}" "${HASHES[$f]}"; done
    printf '\nRequested key-event samples per product: %s. No VPN, rendered UI, rotation, or board closure is asserted.\n' "$CYCLES"
} > "$EVIDENCE/report.md"
blocked_finish
