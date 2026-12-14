#!/usr/bin/env bash
# Capture the Lumen Slint frontend demo screenshot matrix in one fully
# backgrounded compositor stack (native slint render evidence — the slint
# sibling of capture-iced-matrix.sh and capture-bevy-matrix.sh).
#
# Pipeline: build once -> start one private virtual KWin host -> start one
# nested niri inside that host -> launch one demo scenario at a time -> wait
# for the app's CAPTURE_READY marker -> bind the screenshot to the exact
# PID/app-id/window-id via niri IPC -> publish the PNG plus a manifest into
# .evidence/corpora/slint/. The operator's Wayland session is never contacted:
# the nested niri's winit window lives inside the invisible
# `kwin_wayland --virtual` host, so nothing can pop up on or steal focus from
# the operator's desktop, and no compositor UI chrome (hotkey overlay etc.)
# is ever mapped.
#
# Usage:
#   bash scripts/capture-slint-matrix.sh                  # full matrix
#   bash scripts/capture-slint-matrix.sh overview-dark    # one scenario
#   INFILTRATOR_CAPTURE_SCENARIOS=a,b bash scripts/capture-slint-matrix.sh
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

APP_ID="infiltrator-slint"
APP_TITLE="Lumen"
SLINT_CAPTURE_PROFILE="${SLINT_CAPTURE_PROFILE:-debug}"
case "$SLINT_CAPTURE_PROFILE" in
  debug|release) ;;
  *)
    printf 'usage: SLINT_CAPTURE_PROFILE must be debug or release (got %s)\n' \
      "$SLINT_CAPTURE_PROFILE" >&2
    exit 2
    ;;
esac
APP="${CARGO_TARGET_DIR:-$REPO/target}/$SLINT_CAPTURE_PROFILE/infiltrator-slint"
CANONICAL_MATRIX="$REPO/scripts/capture_slint_scenarios.tsv"
MATRIX_SRC="${INFILTRATOR_CAPTURE_MATRIX:-$CANONICAL_MATRIX}"
OUT_DIR="${INFILTRATOR_CAPTURE_OUT_DIR:-$REPO/.evidence/corpora/slint}"
MANIFEST_PUBLISHED="$OUT_DIR/manifest.tsv"
EVIDENCE_ROOT="$REPO/.evidence/captures/slint"
RUN_STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
GIT_HEAD="$(git rev-parse --short=12 HEAD 2>/dev/null || printf 'no-git')"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  WORKTREE_STATE=dirty
else
  WORKTREE_STATE=clean
fi
RUN_ID="${RUN_STAMP}_${GIT_HEAD}_${WORKTREE_STATE}_$$"
RUN_DIR="$EVIDENCE_ROOT/$RUN_ID"
# The capture build defaults to the offline-safe feature set; a receipt run
# that must prove the Skia channel passes SLINT_CAPTURE_FEATURES=gpu-skia,capture-tools.
SLINT_CAPTURE_FEATURES="${SLINT_CAPTURE_FEATURES:-gpu-skia,capture-tools}"
# Optional SLINT_DEBUG_PERFORMANCE payload (e.g. refresh_lazy,console) recorded
# into each scenario's app.log for frame-rate receipts.
SLINT_CAPTURE_PERF="${SLINT_CAPTURE_PERF:-}"
# Pixel receipts stay deterministic on software GL. A performance receipt can
# select hardware GL and keep each scenario alive for a bounded soak period.
SLINT_CAPTURE_GL="${SLINT_CAPTURE_GL:-software}"
SLINT_CAPTURE_SOAK_SECONDS="${SLINT_CAPTURE_SOAK_SECONDS:-0}"
case "$SLINT_CAPTURE_GL" in
  software) export LIBGL_ALWAYS_SOFTWARE=1 ;;
  hardware) unset LIBGL_ALWAYS_SOFTWARE ;;
  *)
    printf 'usage: SLINT_CAPTURE_GL must be software or hardware (got %s)\n' \
      "$SLINT_CAPTURE_GL" >&2
    exit 2
    ;;
esac
case "$SLINT_CAPTURE_SOAK_SECONDS" in
  0|[1-9]|[1-9][0-9]) ;;
  *)
    printf 'usage: SLINT_CAPTURE_SOAK_SECONDS must be 0..99 (got %s)\n' \
      "$SLINT_CAPTURE_SOAK_SECONDS" >&2
    exit 2
    ;;
esac
# The linker writes large temporary objects; keep them beside the build output
# so a busy shared /tmp cannot fail the capture build with a quota error.
BUILD_TMP="${CAPTURE_BUILD_TMP:-${CARGO_TARGET_DIR:-$REPO/target}/capture-tmp}"
mkdir -p "$BUILD_TMP"
RUNTIME_DIR="$(mktemp -d /tmp/infiltrator-slint-niri.XXXXXX)"
CONF="$RUN_DIR/niri-capture.kdl"
METADATA="$RUN_DIR/capture-metadata.txt"
NIRI_OUTPUTS="$RUN_DIR/niri-outputs.json"
MANIFEST="$RUN_DIR/capture-manifest.tsv"
KWIN_RUNTIME=""
KWIN_DISPLAY=""

MARKER_TIMEOUT_ITERS=120
WINDOW_TIMEOUT_ITERS=80
KWIN_START_ITERS=40
NIRI_START_ITERS=60

NIRI_PID=""
NIRI_PGID=""
APP_PID=""
APP_PGID=""
KWIN_PID=""
KWIN_PGID=""
NIRI_SOCK=""
NIRI_IPC=""
KEEP_RUNTIME=0
START_EPOCH="$(date +%s)"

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

process_cpu_ticks() {
  awk '{print $14 + $15}' "/proc/$1/stat" 2>/dev/null
}

write_soak_receipt() {
  local pid="$1" output="$2" duration="$3"
  local hz start end status
  hz="$(getconf CLK_TCK)"
  start="$(process_cpu_ticks "$pid")"
  sleep "$duration"
  end="$(process_cpu_ticks "$pid")"
  status=ok
  if [ -z "$start" ] || [ -z "$end" ]; then
    status=failed-process-ended
    end="${end:-$start}"
  fi
  awk -v hz="$hz" -v start="${start:-0}" -v end="${end:-0}" \
    -v duration="$duration" -v status="$status" 'BEGIN {
      cpu = (end - start) / hz
      printf "soak_seconds=%d\n", duration
      printf "cpu_seconds=%.3f\n", cpu
      printf "cpu_percent=%.2f\n", 100 * cpu / duration
      printf "status=%s\n", status
    }' >"$output"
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

# Preflight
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
mkdir -p "$RUN_DIR" "$OUT_DIR"
chmod 700 "$RUNTIME_DIR"

# Matrix check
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
[ "$SCENARIO_COUNT" -gt 0 ] || {
  printf 'capture matrix is empty: %s\n' "$MATRIX" >&2
  exit 2
}
# Nothing in the published tree is deleted up front. An interrupted or failing
# run must never destroy the corpus it was only trying to refresh: the batch
# publishes images, then its index, then sweeps the pixels the batch did not
# produce. A filtered run is diagnostic and never touches the published tree.

# Build
SOURCE_FINGERPRINT="$(python3 scripts/parity/visual_receipts.py --fingerprint)"
printf 'build: cargo build --quiet -p infiltrator-slint --profile %s (features: %s) --bin infiltrator-slint\n' \
  "$SLINT_CAPTURE_PROFILE" "$SLINT_CAPTURE_FEATURES"
if [ "$SLINT_CAPTURE_PROFILE" = release ]; then
  timeout --kill-after=10s 20m env TMPDIR="$BUILD_TMP" \
    cargo build --release --quiet -p infiltrator-slint --features "$SLINT_CAPTURE_FEATURES" --bin infiltrator-slint
else
  timeout --kill-after=10s 20m env TMPDIR="$BUILD_TMP" \
    cargo build --quiet -p infiltrator-slint --features "$SLINT_CAPTURE_FEATURES" --bin infiltrator-slint
fi
[ -x "$APP" ] || fail_hard "slint binary was not produced: $APP"
APP="$(python3 scripts/parity/product_build.py --surface slint --binary "$APP" --output "$RUN_DIR/product-build.json")"
BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"

# Receipt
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
  printf 'build_profile=%s\n' "$SLINT_CAPTURE_PROFILE"
  printf 'build_features=%s\n' "$SLINT_CAPTURE_FEATURES"
  printf 'capture_gl=%s\n' "$SLINT_CAPTURE_GL"
  printf 'soak_seconds=%s\n' "$SLINT_CAPTURE_SOAK_SECONDS"
  printf 'slint_debug_performance=%s\n' "${SLINT_CAPTURE_PERF:-off}"
  printf 'app_id=%s\n' "$APP_ID"
  printf 'matrix=%s\n' "$MATRIX_SRC"
  printf 'scenario_count=%s\n' "$SCENARIO_COUNT"
  printf 'niri_host=kwin-wayland-virtual\n'
  printf 'command=bash scripts/capture-slint-matrix.sh\n'
} >"$METADATA"
printf 'scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth\theight\tbytes\tsha256\tstatus\tlocale\n' >"$MANIFEST"

# Config KDL
cat >"$CONF" <<KDL
screenshot-path "$RUNTIME_DIR/shot.png"
hotkey-overlay {
    skip-at-startup
}
output "winit" {
    scale 1
}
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
    match title="^Lumen\$"
    open-floating true
}
KDL
if ! validate_out="$(timeout 10s niri validate --config "$CONF" 2>&1)"; then
  printf '%s\n' "$validate_out" >&2
  fail_hard "generated niri config failed validation: $CONF"
fi

start_capture_host() {
  KWIN_RUNTIME="$(mktemp -d /tmp/infiltrator-slint-kwin.XXXXXX)"
  KWIN_DISPLAY="$KWIN_RUNTIME/wayland-outer"
  chmod 700 "$KWIN_RUNTIME"
  local kwin_log="$RUN_DIR/kwin-wayland.log"
  # Only the isolated large-viewport rig needs more than the normal host height.
  local host_height=1080
  if [ "${INFILTRATOR_CAPTURE_LARGE_OUTPUT:-0}" = 1 ]; then
    host_height=1600
  fi
  XDG_RUNTIME_DIR="$KWIN_RUNTIME" WAYLAND_DISPLAY= DISPLAY= \
    QT_QPA_PLATFORM=wayland setsid timeout --foreground --kill-after=10s 50m \
    kwin_wayland --virtual --socket=wayland-outer --width=1920 --height="$host_height" \
      --scale=1 --no-global-shortcuts --no-lockscreen \
    &>"$kwin_log" & KWIN_PID=$!
  KWIN_PGID=""
  local i
  for i in $(seq 1 40); do
    KWIN_PGID="$(process_group "$KWIN_PID")"
    [ "$KWIN_PGID" = "$KWIN_PID" ] && break
    sleep 0.1
  done
  if [ "$KWIN_PGID" != "$KWIN_PID" ]; then
    printf 'BLOCKED (compositor): virtual KWin did not obtain a private process group; evidence retained at %s\n' \
      "$RUN_DIR" >&2
    return 1
  fi
  for i in $(seq 1 "$KWIN_START_ITERS"); do
    [ -S "$KWIN_DISPLAY" ] && break
    sleep 0.2
  done
  if ! kill -0 "$KWIN_PID" 2>/dev/null || [ ! -S "$KWIN_DISPLAY" ]; then
    printf 'BLOCKED (compositor): virtual KWin did not start; tail of log:\n' >&2
    tail -20 "$kwin_log" >&2
    return 1
  fi
  printf 'background capture host: kwin_wayland --virtual (%s)\n' "$KWIN_DISPLAY"
}

start_capture_host || exit 3

XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$KWIN_DISPLAY" DISPLAY= \
  RUST_LOG=niri=info \
  setsid timeout --foreground --kill-after=10s 50m niri --config "$CONF" \
  >"$RUN_DIR/niri.log" 2>&1 &
NIRI_PID=$!
NIRI_PGID="$(process_group "$NIRI_PID")"
[ "$NIRI_PGID" = "$NIRI_PID" ] || {
  printf 'BLOCKED (compositor): nested niri did not obtain a private process group\n' >&2
  exit 3
}

NIRI_SOCK=""
NIRI_IPC=""
for _ in $(seq 1 "$NIRI_START_ITERS"); do
  if ! kill -0 "$NIRI_PID" 2>/dev/null; then
    break
  fi
  NIRI_SOCK="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'wayland-[0-9]*' \
    -printf '%f\n' -quit 2>/dev/null || true)"
  if [ -z "$NIRI_SOCK" ]; then
    NIRI_SOCK="$(grep -oE 'listening on Wayland socket: wayland-[0-9]+' \
      "$RUN_DIR/niri.log" 2>/dev/null | tail -1 | awk '{ print $NF }' || true)"
  fi
  NIRI_IPC="$(find "$RUNTIME_DIR" -maxdepth 1 -type s -name 'niri.*.sock' \
    -print -quit 2>/dev/null || true)"
  if [ -z "$NIRI_IPC" ]; then
    NIRI_IPC="$(grep -oE "$RUNTIME_DIR/niri\.[^ ]*\.sock" "$RUN_DIR/niri.log" | head -1 || true)"
  fi
  if [ -n "$NIRI_SOCK" ] && [ -S "$RUNTIME_DIR/$NIRI_SOCK" ] && [ -n "$NIRI_IPC" ]; then
    break
  fi
  sleep 0.2
done
if ! kill -0 "$NIRI_PID" 2>/dev/null || [ -z "$NIRI_SOCK" ] || [ -z "$NIRI_IPC" ]; then
  {
    printf 'BLOCKED (compositor): nested niri never came up'
    printf ' (wayland socket: %s, ipc socket: %s)\n' "${NIRI_SOCK:-none}" "${NIRI_IPC:-none}"
    printf 'tail of %s:\n' "$RUN_DIR/niri.log"
  } >&2
  tail -30 "$RUN_DIR/niri.log" >&2 || true
  exit 3
fi

NIRI_OUTPUTS_TMP="$RUN_DIR/niri-outputs.json.tmp"
OUTPUT_READY=0
for _ in $(seq 1 30); do
  if niri_ipc -j outputs >"$NIRI_OUTPUTS_TMP" 2>"$RUN_DIR/niri-outputs-error.log" \
    && jq -e '((type == "object" and (.winit | type == "object") and .winit.name == "winit") or (type == "array" and length == 1 and .[0].name == "winit"))' \
      "$NIRI_OUTPUTS_TMP" >/dev/null 2>&1; then
    mv "$NIRI_OUTPUTS_TMP" "$NIRI_OUTPUTS"
    OUTPUT_READY=1
    break
  fi
  sleep 0.5
done
[ "$OUTPUT_READY" -eq 1 ] || {
  printf 'BLOCKED (compositor): nested niri output receipt failed; evidence retained at %s\n' \
    "$RUN_DIR" >&2
  KEEP_RUNTIME=1
  exit 3
}
printf 'compositor: ready (wayland=%s ipc=%s)\n' "$NIRI_SOCK" "$NIRI_IPC"

capture_one() {
  local name="$1" page="$2" skin="$3" window_size="$4" scroll="${5:-}" mascot_frame="${6:-}" mascot_millis="${7:-}" sidebar_expansion="${8:-expanded}" interaction="${9:-}" locale="${10:-zh-CN}"
  # Only this candidate's app child gets the extra owner preferences.
  local -a node_grid_env=()
  if [[ "$name" == proxies-node-grid-medium ]]; then
    [[ "$page" == proxies && "$skin" == forest && "$window_size" == 720x480 ]] || return 1
    node_grid_env=(env INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT=grid)
  fi
  case "$locale" in
    zh-CN|en-US) ;;
    *) printf 'capture locale must be zh-CN or en-US (got %s)\n' "$locale" >&2; return 1 ;;
  esac
  local marker_page="$page"
  local scenario_dir="$RUN_DIR/$name"
  local log="$scenario_dir/app.log"
  local marker="$scenario_dir/marker.log"
  local windows_json="$scenario_dir/windows.json"
  local windows_tmp="$scenario_dir/windows.json.tmp"
  local windows_error="$scenario_dir/windows.err"
  local action="$scenario_dir/action.log"
  local image="$scenario_dir/image.png"
  local exp_w="${window_size%x*}" exp_h="${window_size#*x}"
  local window_id="" window_ready=0 marker_ready=0 action_status=failed
  local width=0 height=0 bytes=0 hash="-"
  local attempt=1

  mkdir -p "$scenario_dir"

  while [ "$attempt" -le 2 ]; do
    if [ "$attempt" -gt 1 ]; then
      archive_capture_attempt "$scenario_dir" "$((attempt - 1))" "$action_status" "$APP_PID" "$window_id"
      printf '  retry %-22s (attempt %d/2)\n' "$name" "$attempt"
    fi
    rm -f "$marker" "$windows_json" "$windows_tmp" "$windows_error" "$action" "$image" "$scenario_dir/rendered-frame.png" "$scenario_dir/diagnostic.png"
    terminate_owned "$APP_PID" "$APP_PGID"
    APP_PID=""
    APP_PGID=""
    window_id=""
    window_ready=0
    marker_ready=0
    action_status=failed
    width=0
    height=0
    bytes=0
    hash="-"

    printf '  start %-22s page=%-8s skin=%-5s window=%s\n' \
      "$name" "$page" "$skin" "$window_size"
    local -a perf_env=()
    if [ -n "$SLINT_CAPTURE_PERF" ]; then
      perf_env+=("SLINT_DEBUG_PERFORMANCE=$SLINT_CAPTURE_PERF")
    fi
    env XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$NIRI_SOCK" DISPLAY= \
      "${perf_env[@]}" \
      INFILTRATOR_DEMO=1 \
      INFILTRATOR_LANG="$locale" \
      INFILTRATOR_CAPTURE_LANG="$locale" \
      INFILTRATOR_PAGE="$page" \
      INFILTRATOR_SCENARIO="$interaction" \
      INFILTRATOR_SKIN="$skin" \
      INFILTRATOR_WINDOW_SIZE="$window_size" \
      INFILTRATOR_SCROLL="$scroll" \
      INFILTRATOR_MASCOT_FRAME="$mascot_frame" \
      INFILTRATOR_MASCOT_MILLIS="$mascot_millis" \
      INFILTRATOR_SIDEBAR_EXPANSION="$sidebar_expansion" \
      INFILTRATOR_CAPTURE_MARKER="$marker" \
      "${node_grid_env[@]}" setsid "$APP" --demo >"$log" 2>&1 &
    APP_PID=$!
    APP_PGID="$(process_group "$APP_PID")"

    if [ "$APP_PGID" = "$APP_PID" ]; then
      for _ in $(seq 1 "$WINDOW_TIMEOUT_ITERS"); do
        if niri_ipc -j windows >"$windows_tmp" 2>"$windows_error" \
          && jq -e --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" \
            'any(.[]; ((.pid | tostring) == $pid) and (.title == $title or .app_id == $app))' \
            "$windows_tmp" >/dev/null 2>&1; then
          mv "$windows_tmp" "$windows_json"
          window_id="$(jq -r --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" \
            '.[] | select(((.pid | tostring) == $pid) and (.title == $title or .app_id == $app)) | .id' \
            "$windows_json" | head -1)"
          window_ready=1
          break
        fi
        kill -0 "$APP_PID" 2>/dev/null || break
        sleep 0.25
      done

      for _ in $(seq 1 "$MARKER_TIMEOUT_ITERS"); do
        if grep -q "CAPTURE_READY page=$marker_page skin=$skin" "$marker" 2>/dev/null; then
          marker_ready=1
          break
        fi
        kill -0 "$APP_PID" 2>/dev/null || break
        sleep 0.25
      done
    fi

    if [ "$marker_ready" -eq 1 ] && [ "$SLINT_CAPTURE_SOAK_SECONDS" -gt 0 ]; then
      write_soak_receipt "$APP_PID" "$scenario_dir/performance.txt" "$SLINT_CAPTURE_SOAK_SECONDS"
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
      && jq -e --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" --arg id "$window_id" \
        'any(.[]; ((.pid | tostring) == $pid) and (.title == $title or .app_id == $app) and ((.id | tostring) == $id))' \
        "$windows_tmp" >/dev/null 2>&1; then
      mv "$windows_tmp" "$windows_json"
      local shot
      for shot in 1 2 3 4 5; do
        rm -f "$image"
        if NIRI_SOCKET="$NIRI_IPC" timeout 8s niri msg action screenshot-window \
          --id "$window_id" --write-to-disk true --path "$image" >>"$action" 2>&1; then
          for _ in $(seq 1 20); do
            [ -s "$image" ] && break
            sleep 0.1
          done
          action_status=ok
          break
        fi
        sleep 0.25
      done
    fi

    if [ "$action_status" = ok ]; then
      # The receipt is the settled file: one read of the size and the digest
      # together, after the compositor stopped growing the PNG. Hashing an
      # in-flight write indexed bytes that no longer exist.
      local settled
      if settled="$(capture_settled_image "$image" 5000)"; then
        read -r bytes hash <<<"$settled"
      fi
      if [ "${bytes:-0}" -gt 5000 ] && dims="$(png_dims "$image")"; then
        read -r width height <<<"$dims"
        if [ "$width" -ne "$exp_w" ] || [ "$height" -ne "$exp_h" ]; then
          action_status="failed-dims ($width x $height, different from requested $window_size)"
        fi
      else
        action_status=failed
      fi
    fi

    case "$action_status" in
    ok) break ;;
    failed-dims*) break ;;
    esac
    if ! kill -0 "$APP_PID" 2>/dev/null; then
      break
    fi
    attempt=$((attempt + 1))
  done

  if [ "$action_status" != ok ] && [ "$action_status" != "failed-dims"* ]; then
    if [ "$window_ready" -eq 0 ]; then
      action_status="failed-window (no pid+identity match via niri IPC)"
    elif [ "$marker_ready" -eq 0 ]; then
      action_status="failed-marker (no CAPTURE_READY within ${MARKER_TIMEOUT_ITERS}x0.25s)"
    fi
  fi

  if [ "$action_status" = ok ]; then
    printf '  pass  %-22s %sx%s %s B\n' "$name" "$width" "$height" "$bytes"
  else
    printf '  FAIL  %-22s %s (app log: %s)\n' "$name" "$action_status" "$log" >&2
    width=0
    height=0
    bytes=0
    hash="-"
  fi
  grep 'CAPTURE_READY' "$marker" 2>/dev/null | sed "s/^/$name\t/" \
    >>"$RUN_DIR/capture-markers.log" || true
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$page" "$skin" "$window_size" \
    "$APP_PID" "$window_id" "$width" "$height" "$bytes" "$hash" "$action_status" "$locale" \
    >>"$MANIFEST"

  if [ "$action_status" != ok ] && [ "$window_ready" -eq 1 ]; then
    niri_ipc action screenshot-window --id "$window_id" --write-to-disk true \
      --path "$scenario_dir/diagnostic.png" >>"$action" 2>&1 || true
  fi
  terminate_owned "$APP_PID" "$APP_PGID"
  archive_capture_attempt "$scenario_dir" "$((attempt > 2 ? 2 : attempt))" "$action_status" "$APP_PID" "$window_id"
  APP_PID=""
  APP_PGID=""
  [ "$action_status" = ok ]
}

: >"$RUN_DIR/capture-markers.log"
FAILURES=0
FAILED_NAMES=""
# IFS whitespace collapses consecutive tabs, which silently shifts every
# column after an empty field (the mascot frame landed in `scroll` and no
# notes were ever published). awk replaces empty fields with a placeholder so
# the read always sees exactly ten fields, including the owner preference, the
# explicit business interaction and the locale fact. A shell-form receipt has no interaction;
# deriving it from the scenario name would ask the demo to open a business
# that the row never named.
while IFS=$'\t' read -r name page skin window_size scroll mascot_frame mascot_millis sidebar_expansion interaction locale; do
  [ "$name" = name ] && continue
  [ "$scroll" = "-" ] && scroll=""
  [ "$mascot_frame" = "-" ] && mascot_frame=""
  [ "$mascot_millis" = "-" ] && mascot_millis=""
  [ "$sidebar_expansion" = "-" ] && sidebar_expansion="expanded"
  [ "$interaction" = "-" ] && interaction=""
  [ "$locale" = "-" ] && locale="${INFILTRATOR_LANG:-zh-CN}"
  [ -n "$name" ] || continue
  if ! capture_one "$name" "$page" "$skin" "$window_size" "$scroll" "$mascot_frame" "$mascot_millis" "${sidebar_expansion:-expanded}" "$interaction" "$locale"; then
    FAILURES=$((FAILURES + 1))
    FAILED_NAMES="$FAILED_NAMES $name"
  fi
done < <(awk -F '\t' 'BEGIN { OFS="\t" } { for (i = 1; i <= NF; i++) if ($i == "") $i = "-"; print }' "$MATRIX")

if [ -n "$SCENARIO_FILTER" ]; then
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

# A matrix OVERRIDE is a diagnostic too, even when no scenario name was
# filtered: the run then covers a different set of scenarios than the
# published corpus, so publishing it would sweep away every receipt the
# batch did not produce. This used to publish the override, and the
# stale-pixel sweep then deleted 192 valid receipts of the previous full
# batch. Only the canonical matrix may publish.
if [ "$MATRIX_SRC" != "$CANONICAL_MATRIX" ]; then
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

# Publication is a batch: images first, then the index they belong to, then the
# stale-pixel sweep. A published screenshot is only as fresh as the run that
# produced it, so every PNG this batch did not publish is deleted at once and
# old pixels can never be cited.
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
