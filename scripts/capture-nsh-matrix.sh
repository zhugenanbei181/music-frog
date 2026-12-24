#!/usr/bin/env bash
# Capture the NSH native screenshot matrix in one isolated compositor stack.
#
# Pipeline: build the real product binary with `capture-tools` -> archive its
# immutable build identity -> start one private virtual KWin host -> start one
# nested niri inside it -> launch one NSH capture fixture at a time -> wait for
# CAPTURE_READY -> bind the compositor screenshot to the exact PID/app-id/window
# -> publish the PNG and manifest. The operator's Wayland session is never
# contacted.
#
# Usage:
#   bash scripts/capture-nsh-matrix.sh                  # full canonical matrix
#   bash scripts/capture-nsh-matrix.sh overview-dark    # one scenario
#   INFILTRATOR_CAPTURE_SCENARIOS=a,b bash scripts/capture-nsh-matrix.sh
#
# Exit codes: 0 all scenarios pass; 1 some scenarios failed (evidence kept);
# 2 preflight/usage error; 3 BLOCKED (compositor never came up).
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO"
source "$REPO/scripts/parity/capture_attempt.sh"
export RUSTC_WRAPPER=

if [ "$#" -gt 1 ]; then
  printf 'usage: %s [scenario[,scenario...]]\n' "$0" >&2
  exit 2
fi
case "${INFILTRATOR_CAPTURE_SCENARIOS:-${1:-}}" in
  *$'\n'*)
    printf 'scenario filter must be one comma-separated line\n' >&2
    exit 2
    ;;
esac

APP_ID="com.musicfrog.capture.nsh"
NSH_CAPTURE_PROFILE="${NSH_CAPTURE_PROFILE:-debug}"
case "$NSH_CAPTURE_PROFILE" in
  debug|release) ;;
  *)
    printf 'usage: NSH_CAPTURE_PROFILE must be debug or release (got %s)\n' \
      "$NSH_CAPTURE_PROFILE" >&2
    exit 2
    ;;
esac
APP="${CARGO_TARGET_DIR:-$REPO/target}/$NSH_CAPTURE_PROFILE/infiltrator-nsh"
CANONICAL_MATRIX="$REPO/scripts/parity/capture_nsh_scenarios.tsv"
MATRIX_SRC="${INFILTRATOR_CAPTURE_MATRIX:-$CANONICAL_MATRIX}"
OUT_DIR="${INFILTRATOR_CAPTURE_OUT_DIR:-$REPO/.evidence/corpora/0.81/nsh}"
MANIFEST_PUBLISHED="$OUT_DIR/manifest.tsv"
EVIDENCE_ROOT="$REPO/.evidence/captures/nsh"
RUN_STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
GIT_HEAD="$(git rev-parse --short=12 HEAD 2>/dev/null || printf 'no-git')"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  WORKTREE_STATE=dirty
else
  WORKTREE_STATE=clean
fi
RUN_ID="${RUN_STAMP}_${GIT_HEAD}_${WORKTREE_STATE}_$$"
RUN_DIR="$EVIDENCE_ROOT/$RUN_ID"
NSH_CAPTURE_FEATURES="${NSH_CAPTURE_FEATURES:-capture-tools}"
LOCALE="${INFILTRATOR_LANG:-zh-CN}"
case "$LOCALE" in
  zh-CN|en-US) ;;
  *)
    printf 'capture locale must be zh-CN or en-US (got %s)\n' "$LOCALE" >&2
    exit 2
    ;;
esac
BUILD_TMP="${CAPTURE_BUILD_TMP:-${CARGO_TARGET_DIR:-$REPO/target}/capture-tmp}"
mkdir -p "$BUILD_TMP"
RUNTIME_DIR="$(mktemp -d /tmp/infiltrator-nsh-niri.XXXXXX)"
KWIN_RUNTIME=""
KWIN_DISPLAY=""
CONF="$RUN_DIR/niri-capture.kdl"
METADATA="$RUN_DIR/capture-metadata.txt"
MANIFEST="$RUN_DIR/capture-manifest.tsv"

KWIN_PID=""
KWIN_PGID=""
NIRI_PID=""
NIRI_PGID=""
APP_PID=""
APP_PGID=""
NIRI_SOCK=""
NIRI_IPC=""
KEEP_RUNTIME=0
START_EPOCH="$(date +%s)"

MARKER_TIMEOUT_ITERS=120
WINDOW_TIMEOUT_ITERS=80
KWIN_START_ITERS=40
NIRI_START_ITERS=60
BUILD_TIMEOUT="${MUSICFROG_CAPTURE_BUILD_TIMEOUT:-60m}"

source "$REPO/scripts/parity/process_ownership.sh"

terminate_owned() {
  local pid="$1" pgid="$2"
  [ -n "$pid" ] || return 0
  if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
    kill -TERM -- "-$pgid" 2>/dev/null || true
  else
    kill -TERM "$pid" 2>/dev/null || true
  fi
  for _ in $(seq 1 20); do
    if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
      kill -0 -- "-$pgid" 2>/dev/null || break
    else
      kill -0 "$pid" 2>/dev/null || break
    fi
    sleep 0.1
  done
  if [[ "$pgid" =~ ^[0-9]+$ ]] && [ "$pgid" = "$pid" ]; then
    kill -0 -- "-$pgid" 2>/dev/null && kill -KILL -- "-$pgid" 2>/dev/null || true
  elif kill -0 "$pid" 2>/dev/null; then
    kill -KILL "$pid" 2>/dev/null || true
  fi
  wait "$pid" 2>/dev/null || true
}

niri_ipc() {
  NIRI_SOCKET="$NIRI_IPC" timeout 3s niri msg "$@"
}

fail_hard() {
  printf '%s\n' "$1" >&2
  exit "${2:-1}"
}

cleanup() {
  if [ -n "$NIRI_IPC" ] && [ -S "$NIRI_IPC" ]; then
    niri_ipc action quit >/dev/null 2>&1 || true
    for _ in $(seq 1 10); do
      kill -0 "$NIRI_PID" 2>/dev/null || break
      sleep 0.1
    done
  fi
  terminate_owned "$APP_PID" "$APP_PGID"
  terminate_owned "$NIRI_PID" "$NIRI_PGID"
  terminate_owned "$KWIN_PID" "$KWIN_PGID"
  if [ -n "$KWIN_RUNTIME" ] && [ -d "$KWIN_RUNTIME" ]; then
    rm -rf -- "$KWIN_RUNTIME"
  fi
  if [ "$KEEP_RUNTIME" -eq 1 ] && [ -d "$RUNTIME_DIR" ]; then
    mv "$RUNTIME_DIR" "${RUNTIME_DIR}-debug" 2>/dev/null || true
  else
    rm -rf -- "$RUNTIME_DIR"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

png_dims() {
  python3 - "$1" <<'PY'
import struct
import sys

try:
    with open(sys.argv[1], "rb") as f:
        head = f.read(24)
    if head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        raise ValueError("not a PNG IHDR")
    width, height = struct.unpack(">II", head[16:24])
    print(width, height)
except Exception:
    raise SystemExit(1)
PY
}

for command in awk cargo find git jq niri python3 ps sha256sum setsid stat timeout; do
  command -v "$command" >/dev/null 2>&1 || {
    printf 'required capture command is unavailable: %s\n' "$command" >&2
    exit 2
  }
done
command -v kwin_wayland >/dev/null 2>&1 || {
  printf 'background capture requires kwin_wayland --virtual; it is not installed\n' >&2
  exit 2
}
[ -f "$MATRIX_SRC" ] || fail_hard "capture matrix does not exist: $MATRIX_SRC" 2
mkdir -p "$RUN_DIR" "$OUT_DIR"
chmod 700 "$RUNTIME_DIR"

SCENARIO_FILTER="${INFILTRATOR_CAPTURE_SCENARIOS:-${1:-}}"
MATRIX="$MATRIX_SRC"
if [ -n "$SCENARIO_FILTER" ]; then
  MATRIX="$RUN_DIR/scenarios-selected.tsv"
  awk -F '\t' -v list="$SCENARIO_FILTER" '
    BEGIN {
      count = split(list, names, ",")
      for (i = 1; i <= count; i++) wanted[names[i]] = 1
    }
    NR == 1 || wanted[$1] { print }
  ' "$MATRIX_SRC" >"$MATRIX"
  [ "$(wc -l <"$MATRIX")" -gt 1 ] || {
    printf 'no scenarios matched INFILTRATOR_CAPTURE_SCENARIOS=%s (source: %s)\n' \
      "$SCENARIO_FILTER" "$MATRIX_SRC" >&2
    exit 2
  }
fi
SCENARIO_COUNT="$(awk -F '\t' 'NR > 1 && $1 != "" { count += 1 } END { print count + 0 }' "$MATRIX")"
[ "$SCENARIO_COUNT" -gt 0 ] || fail_hard "capture matrix is empty: $MATRIX" 2

SOURCE_FINGERPRINT="$(python3 scripts/parity/visual_receipts.py --fingerprint)"
if [ "$NSH_CAPTURE_PROFILE" = release ]; then
  timeout --kill-after=10s "$BUILD_TIMEOUT" env TMPDIR="$BUILD_TMP" \
    cargo build --locked --quiet -p infiltrator-nsh --features "$NSH_CAPTURE_FEATURES" \
    --release --bin infiltrator-nsh
else
  timeout --kill-after=10s "$BUILD_TIMEOUT" env TMPDIR="$BUILD_TMP" \
    cargo build --locked --quiet -p infiltrator-nsh --features "$NSH_CAPTURE_FEATURES" \
    --bin infiltrator-nsh
fi
[ -x "$APP" ] || fail_hard "NSH binary was not produced: $APP"
APP="$(python3 scripts/parity/product_build.py --surface nsh --binary "$APP" --output "$RUN_DIR/product-build.json")"
BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"

CAPTURED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
{
  printf 'run_id=%s\n' "$RUN_ID"
  printf 'captured_at=%s\n' "$CAPTURED_AT"
  printf 'git_head=%s\n' "$GIT_HEAD"
  printf 'worktree=%s\n' "$WORKTREE_STATE"
  printf 'rust=%s\n' "$(rustc -V 2>/dev/null || printf 'unknown')"
  printf 'niri=%s\n' "$(niri --version)"
  printf 'binary=%s\n' "${APP#$REPO/}"
  printf 'build_manifest=%s\n' "$(dirname "${APP#$REPO/}")/build.json"
  printf 'binary_sha256=%s\n' "$BINARY_SHA256"
  printf 'source_fingerprint=%s\n' "$SOURCE_FINGERPRINT"
  printf 'build_profile=%s\n' "$NSH_CAPTURE_PROFILE"
  printf 'build_features=%s\n' "$NSH_CAPTURE_FEATURES"
  printf 'app_id=%s\n' "$APP_ID"
  printf 'matrix=%s\n' "$MATRIX_SRC"
  printf 'scenario_count=%s\n' "$SCENARIO_COUNT"
  printf 'niri_host=kwin-wayland-virtual\n'
  printf 'command=bash scripts/capture-nsh-matrix.sh\n'
} >"$METADATA"
printf 'scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth\theight\tbytes\tsha256\tstatus\tlocale\n' >"$MANIFEST"

cat >"$CONF" <<KDL
screenshot-path "$RUNTIME_DIR/shot.png"
hotkey-overlay {
    skip-at-startup
}
output "winit" {
    scale 1
}
// Niri draws its focus ring and border as a background rectangle behind a
// window, so it shows through the rounded corners a client-side decorated
// window leaves. A capture frame is judged on its pixels, and a compositor
// artifact in the corner would be charged to the navigation column as if the
// shell had painted chrome there. Asking clients to omit their client-side
// decorations makes niri draw the ring around the window instead, so the
// frame carries the product's own pixels.
prefer-no-csd
layout {
    focus-ring {
        off
    }
    border {
        off
    }
    shadow {
        off
    }
}
window-rule {
    match app-id="$APP_ID"
    open-floating true
}
KDL
if ! validate_out="$(timeout 10s niri validate --config "$CONF" 2>&1)"; then
  printf '%s\n' "$validate_out" >&2
  fail_hard "generated niri config failed validation: $CONF"
fi

KWIN_RUNTIME="$(mktemp -d /tmp/infiltrator-nsh-kwin.XXXXXX)"
KWIN_DISPLAY="$KWIN_RUNTIME/wayland-outer"
chmod 700 "$KWIN_RUNTIME"
XDG_RUNTIME_DIR="$KWIN_RUNTIME" WAYLAND_DISPLAY= DISPLAY= \
  QT_QPA_PLATFORM=wayland setsid timeout --foreground --kill-after=10s 50m \
  kwin_wayland --virtual --socket=wayland-outer --width=1920 --height=1600 \
    --scale=1 --no-global-shortcuts --no-lockscreen \
  &>"$RUN_DIR/kwin-wayland.log" & KWIN_PID=$!
KWIN_PGID="$(process_group "$KWIN_PID")"
[ "$KWIN_PGID" = "$KWIN_PID" ] || {
  printf 'BLOCKED (compositor): virtual KWin did not obtain a private process group\n' >&2
  exit 3
}
for _ in $(seq 1 "$KWIN_START_ITERS"); do
  [ -S "$KWIN_DISPLAY" ] && break
  sleep 0.2
done
if ! kill -0 "$KWIN_PID" 2>/dev/null || [ ! -S "$KWIN_DISPLAY" ]; then
  printf 'BLOCKED (compositor): virtual KWin did not start; see %s\n' "$RUN_DIR/kwin-wayland.log" >&2
  exit 3
fi

XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$KWIN_DISPLAY" DISPLAY= \
  RUST_LOG=niri=info setsid timeout --foreground --kill-after=10s 50m niri --config "$CONF" \
  >"$RUN_DIR/niri.log" 2>&1 &
NIRI_PID=$!
NIRI_PGID="$(process_group "$NIRI_PID")"
[ "$NIRI_PGID" = "$NIRI_PID" ] || {
  printf 'BLOCKED (compositor): nested niri did not obtain a private process group\n' >&2
  exit 3
}
for _ in $(seq 1 "$NIRI_START_ITERS"); do
  kill -0 "$NIRI_PID" 2>/dev/null || break
  NIRI_SOCK="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'wayland-[0-9]*' -printf '%f\n' -quit 2>/dev/null || true)"
  NIRI_IPC="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'niri.*.sock' -print -quit 2>/dev/null || true)"
  if [ -n "$NIRI_SOCK" ] && [ -S "$RUNTIME_DIR/$NIRI_SOCK" ] && [ -n "$NIRI_IPC" ]; then
    break
  fi
  sleep 0.2
done
if ! kill -0 "$NIRI_PID" 2>/dev/null || [ -z "$NIRI_SOCK" ] || [ -z "$NIRI_IPC" ]; then
  printf 'BLOCKED (compositor): nested niri never came up; see %s\n' "$RUN_DIR/niri.log" >&2
  KEEP_RUNTIME=1
  exit 3
fi

capture_one() {
  local name="$1" page="$2" manifest_page="$3" skin="$4" window_size="$5" interaction="$6" sidebar_expansion="${7:-expanded}"
  # Only this candidate's app child gets the extra owner preferences.
  local -a node_grid_env=()
  if [[ "$name" == proxies-node-grid-medium ]]; then
    [[ "$page" == proxies && "$skin" == forest && "$window_size" == 720x480 ]] || return 1
    node_grid_env=(env INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT=grid)
  fi
  local scenario_dir="$RUN_DIR/$name"
  local log="$scenario_dir/app.log"
  local marker="$scenario_dir/marker.log"
  local image="$scenario_dir/image.png"
  local rendered="$scenario_dir/rendered-frame.png"
  local windows_json="$scenario_dir/windows.json"
  local windows_tmp="$scenario_dir/windows.json.tmp"
  local windows_error="$scenario_dir/windows.err"
  local action="$scenario_dir/action.log"
  local width=0 height=0 bytes=0 hash="-" status=failed window_id="" window_ready=0 marker_ready=0 marker_failure=""
  local exp_w="${window_size%x*}" exp_h="${window_size#*x}"

  mkdir -p "$scenario_dir"
  rm -f "$marker" "$rendered" "$image" "$windows_json" "$windows_tmp" "$windows_error" "$action"
  env XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$NIRI_SOCK" DISPLAY= \
    GDK_BACKEND=wayland GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1 \
    RUST_LOG=info \
    INFILTRATOR_LANG="$LOCALE" \
    INFILTRATOR_CAPTURE_LANG="$LOCALE" \
    INFILTRATOR_PAGE="$page" \
    INFILTRATOR_SCENARIO="$interaction" \
    INFILTRATOR_SKIN="$skin" \
    INFILTRATOR_WINDOW_SIZE="$window_size" \
    INFILTRATOR_SIDEBAR_EXPANSION="$sidebar_expansion" \
    INFILTRATOR_CAPTURE_MARKER="$marker" \
    INFILTRATOR_CAPTURE_RENDERED_FRAME="$rendered" \
    "${node_grid_env[@]}" setsid "$APP" >"$log" 2>&1 &
  APP_PID=$!
  APP_PGID="$(process_group "$APP_PID")"

  if [ "$APP_PGID" = "$APP_PID" ]; then
    for _ in $(seq 1 "$WINDOW_TIMEOUT_ITERS"); do
      if niri_ipc -j windows >"$windows_tmp" 2>"$windows_error" \
        && jq -e --arg app "$APP_ID" --arg pid "$APP_PID" \
          'any(.[]; ((.pid | tostring) == $pid) and (.app_id == $app))' \
          "$windows_tmp" >/dev/null 2>&1; then
        mv "$windows_tmp" "$windows_json"
        window_id="$(jq -r --arg app "$APP_ID" --arg pid "$APP_PID" \
          '.[] | select(((.pid | tostring) == $pid) and (.app_id == $app)) | .id' \
          "$windows_json" | head -1)"
        window_ready=1
        break
      fi
      kill -0 "$APP_PID" 2>/dev/null || break
      sleep 0.25
    done
    for _ in $(seq 1 "$MARKER_TIMEOUT_ITERS"); do
      if grep -q '^CAPTURE_FAILED ' "$marker" 2>/dev/null; then
        marker_failure="$(sed -n 's/^CAPTURE_FAILED //p' "$marker" | head -1)"
        break
      fi
      if grep -q "CAPTURE_READY page=$page skin=$skin" "$marker" 2>/dev/null; then
        marker_ready=1
        break
      fi
      kill -0 "$APP_PID" 2>/dev/null || break
      sleep 0.25
    done
  fi

  if [ -n "$marker_failure" ]; then
    status="failed-marker (CAPTURE_FAILED: $marker_failure)"
  fi

  {
    printf 'app_pid=%s\n' "$APP_PID"
    printf 'window_id=%s\n' "$window_id"
    printf 'requested_window=%s\n' "$window_size"
    printf 'command=niri msg action screenshot-window --id %s --write-to-disk true --path %s\n' \
      "$window_id" "$image"
  } >"$action"

  if [ "$window_ready" -eq 1 ] && [ "$marker_ready" -eq 1 ] \
    && kill -0 "$APP_PID" 2>/dev/null \
    && niri_ipc -j windows >"$windows_tmp" 2>/dev/null \
    && jq -e --arg app "$APP_ID" --arg pid "$APP_PID" --arg id "$window_id" \
      'any(.[]; ((.pid | tostring) == $pid) and (.app_id == $app) and ((.id | tostring) == $id))' \
      "$windows_tmp" >/dev/null 2>&1; then
    mv "$windows_tmp" "$windows_json"
    if [ -n "$interaction" ] && ! grep -q "scenario=$interaction activated=true bounds=" "$marker" 2>/dev/null; then
      status="failed-marker (scenario not activated: $(grep 'scenario=' "$marker" 2>/dev/null | tail -1 || true))"
    else
      for shot in 1 2 3 4 5; do
        rm -f "$image"
        if NIRI_SOCKET="$NIRI_IPC" timeout 8s niri msg action screenshot-window \
          --id "$window_id" --write-to-disk true --path "$image" >>"$action" 2>&1; then
          for _ in $(seq 1 20); do
            [ -s "$image" ] && break
            sleep 0.1
          done
          status=ok
          break
        fi
        sleep 0.25
      done
    fi
  fi

  if [ "$status" = ok ]; then
    if settled="$(capture_settled_image "$image" 5000)"; then
      read -r bytes hash <<<"$settled"
    fi
    if [ "${bytes:-0}" -gt 5000 ] && dims="$(png_dims "$image")"; then
      read -r width height <<<"$dims"
      if [ "$width" -ne "$exp_w" ] || [ "$height" -ne "$exp_h" ]; then
        status="failed-dims ($width x $height, different from requested $window_size)"
      elif [ ! -s "$rendered" ]; then
        status="failed-rendered-frame (no native renderer readback)"
      elif ! rdims="$(png_dims "$rendered")"; then
        status="failed-rendered-frame (unreadable native renderer readback)"
      else
        local rw rh
        read -r rw rh <<<"$rdims"
        if [ "$rw" -ne "$exp_w" ] || [ "$rh" -ne "$exp_h" ]; then
          status="failed-rendered-frame ($rw x $rh, different from requested $window_size)"
        fi
      fi
    else
      status=failed
    fi
  elif [ "$status" = failed ]; then
    if [ "$window_ready" -eq 0 ]; then
      status="failed-window (no pid+app_id match via niri IPC)"
    elif [ "$marker_ready" -eq 0 ]; then
      status="failed-marker (no CAPTURE_READY within ${MARKER_TIMEOUT_ITERS}x0.25s)"
    fi
  fi

  if [ "$status" = ok ]; then
    printf '  pass  %-36s %sx%s %s B\n' "$name" "$width" "$height" "$bytes"
  else
    printf '  FAIL  %-36s %s (app log: %s)\n' "$name" "$status" "$log" >&2
    printf '  diagnostic: %s\n' "$(grep -E 'native capture|panicked at' "$log" 2>/dev/null | tail -1 || true)" >&2
    if [ "$window_ready" -eq 1 ]; then
      niri_ipc action screenshot-window --id "$window_id" --write-to-disk true \
        --path "$scenario_dir/diagnostic.png" >>"$action" 2>&1 || true
    fi
    width=0
    height=0
    bytes=0
    hash="-"
  fi
  grep 'CAPTURE_READY\|^scenario=' "$marker" 2>/dev/null | sed "s/^/$name\t/" \
    >>"$RUN_DIR/capture-markers.log" || true
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$manifest_page" "$skin" "$window_size" \
    "$APP_PID" "$window_id" "$width" "$height" "$bytes" "$hash" "$status" "$LOCALE" \
    >>"$MANIFEST"
  terminate_owned "$APP_PID" "$APP_PGID"
  APP_PID=""
  APP_PGID=""
  [ "$status" = ok ]
}

: >"$RUN_DIR/capture-markers.log"
FAILURES=0
FAILED_NAMES=""
while IFS=$'\t' read -r name page shape skin window_size interaction sidebar_expansion; do
  [ "$name" = name ] && continue
  [ "$shape" = "-" ] && shape="$page"
  [ "$interaction" = "-" ] && interaction=""
  [ "$sidebar_expansion" = "-" ] && sidebar_expansion="expanded"
  [ -n "$name" ] || continue
  if ! capture_one "$name" "$page" "$shape" "$skin" "$window_size" "$interaction" "$sidebar_expansion"; then
    FAILURES=$((FAILURES + 1))
    FAILED_NAMES="$FAILED_NAMES $name"
  fi
done < <(awk -F '\t' 'BEGIN { OFS="\t" } { for (i = 1; i <= NF; i++) if ($i == "") $i = "-"; print }' "$MATRIX")

if [ -n "$SCENARIO_FILTER" ] || [ "$MATRIX_SRC" != "$CANONICAL_MATRIX" ]; then
  printf 'diagnostic run: %d scenario(s) captured under %s; the published corpus and its index are untouched\n' \
    "$SCENARIO_COUNT" "$RUN_DIR"
  ELAPSED=$(( $(date +%s) - START_EPOCH ))
  if [ "$FAILURES" -ne 0 ]; then
    printf 'CAPTURE MATRIX FAILED: %d/%d scenario(s) failed:%s\n' \
      "$FAILURES" "$SCENARIO_COUNT" "$FAILED_NAMES" >&2
    exit 1
  fi
  printf 'CAPTURE DIAGNOSTIC PASS: %d scenario(s) in %ds\n' "$SCENARIO_COUNT" "$ELAPSED"
  exit 0
fi

while IFS= read -r name; do
  [ -s "$RUN_DIR/$name/image.png" ] || fail_hard "ok scenario has no image to publish: $name"
  install -m 644 "$RUN_DIR/$name/image.png" "$OUT_DIR/$name.png"
done < <(awk -F '\t' 'NR > 1 && $11 == "ok" { print $1 }' "$MANIFEST")
install -m 644 "$MANIFEST" "$MANIFEST_PUBLISHED"
sweep_unindexed_pixels "$OUT_DIR" "$MANIFEST"
ELAPSED=$(( $(date +%s) - START_EPOCH ))
if [ "$FAILURES" -ne 0 ]; then
  printf 'CAPTURE MATRIX FAILED: %d/%d scenario(s) failed:%s\n' \
    "$FAILURES" "$SCENARIO_COUNT" "$FAILED_NAMES" >&2
  exit 1
fi
printf 'CAPTURE MATRIX PASS: %d scenario(s) in %ds -> %s\n' \
  "$SCENARIO_COUNT" "$ELAPSED" "$OUT_DIR"
