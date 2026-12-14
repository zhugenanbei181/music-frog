#!/usr/bin/env bash
# Capture the Infiltrator iced-frontend demo screenshot matrix in one fully
# backgrounded compositor stack (native iced render evidence — see
# crates/infiltrator-iced/docs/README.md).
#
# Pipeline: build once -> start one private virtual KWin host -> start one
# nested niri inside that host -> launch one demo scenario at a time -> wait
# for the app's CAPTURE_READY marker -> bind the screenshot to the exact
# PID/app-id/window-id via niri IPC -> publish the PNG plus a manifest into
# .evidence/corpora/iced/. The operator's Wayland session is never contacted:
# the nested niri's winit window lives inside the invisible
# `kwin_wayland --virtual` host, so nothing can pop up on or steal focus from
# the operator's desktop, and no compositor UI chrome (hotkey overlay etc.)
# is ever mapped.
#
# Usage:
#   bash scripts/capture-iced-matrix.sh                  # full matrix
#   bash scripts/capture-iced-matrix.sh proxies-dark     # one scenario
#   INFILTRATOR_CAPTURE_SCENARIOS=a,b bash scripts/capture-iced-matrix.sh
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

APP_ID="infiltrator-iced"
# Runtime check (niri msg -j windows): iced/winit maps the demo window with an
# EMPTY app_id, so app_id cannot be the identity key; the window title is the
# stable observed identifier ("Ice" in every locale). The
# spawned PID stays the authoritative binding either way.
APP_TITLE="Ice"
APP="${CARGO_TARGET_DIR:-$REPO/target}/debug/infiltrator-iced"
MATRIX_SRC="${INFILTRATOR_CAPTURE_MATRIX:-$REPO/scripts/capture_iced_scenarios.tsv}"
CANONICAL_MATRIX="$REPO/scripts/capture_iced_scenarios.tsv"
OUT_DIR="${INFILTRATOR_CAPTURE_OUT_DIR:-$REPO/.evidence/corpora/iced}"
MANIFEST_PUBLISHED="$OUT_DIR/manifest.tsv"
EVIDENCE_ROOT="$REPO/.evidence/captures/iced"
RUN_STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
GIT_HEAD="$(git rev-parse --short=12 HEAD 2>/dev/null || printf 'no-git')"
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
  WORKTREE_STATE=dirty
else
  WORKTREE_STATE=clean
fi
RUN_ID="${RUN_STAMP}_${GIT_HEAD}_${WORKTREE_STATE}_$$"
RUN_DIR="$EVIDENCE_ROOT/$RUN_ID"
# Keep niri's IPC and Wayland socket paths below Linux's sockaddr_un limit even
# when the checkout itself lives under a long mounted workspace path.
# The linker writes large temporary objects; keep them beside the build output
# so a busy shared /tmp cannot fail the capture build with a quota error.
BUILD_TMP="${CAPTURE_BUILD_TMP:-${CARGO_TARGET_DIR:-$REPO/target}/capture-tmp}"
mkdir -p "$BUILD_TMP"
RUNTIME_DIR="$(mktemp -d /tmp/infiltrator-iced-niri.XXXXXX)"
CONF="$RUN_DIR/niri-capture.kdl"
METADATA="$RUN_DIR/capture-metadata.txt"
NIRI_OUTPUTS="$RUN_DIR/niri-outputs.json"
MANIFEST="$RUN_DIR/capture-manifest.tsv"
KWIN_RUNTIME=""
KWIN_DISPLAY=""

MARKER_TIMEOUT_ITERS=120 # 120 * 0.25s = 30s readiness budget
WINDOW_TIMEOUT_ITERS=80  # 80 * 0.25s = 20s window-discovery budget
KWIN_START_ITERS=40      # 40 * 0.2s = 8s virtual-host socket budget
NIRI_START_ITERS=60      # 60 * 0.2s = 12s compositor-start budget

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

window_geometry_matches() {
  local windows_json="$1" pid="$2" id="$3" width="$4" height="$5"
  jq -e --arg pid "$pid" --arg id "$id" --arg width "$width" --arg height "$height" \
    'any(.[]; ((.pid | tostring) == $pid)
      and ((.id | tostring) == $id)
      and (.layout.window_size == [($width | tonumber), ($height | tonumber)])
      and (.layout.tile_size == [($width | tonumber), ($height | tonumber)]))' \
    "$windows_json" >/dev/null 2>&1
}

niri_ipc() {
  # Run a niri msg command against the nested compositor's IPC socket.
  NIRI_SOCKET="$NIRI_IPC" timeout 3s niri msg "$@"
}

fail_hard() {
  printf '%s\n' "$1" >&2
  exit "${2:-1}"
}

cleanup() {
  # Order matters: ask the nested niri to quit over IPC first (graceful), then
  # tear down app/niri/kwin process groups, then remove the private runtime
  # dirs. Run evidence under target/iced-evidence/ is always preserved.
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
  # Print "<width> <height>" for a PNG by reading the IHDR header directly
  # (no third-party image library required).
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

# ---------------------------------------------------------------- preflight --
for command in awk cargo find git jq niri python3 ps sha256sum setsid stat timeout; do
  command -v "$command" >/dev/null 2>&1 || {
    printf 'required capture command is unavailable: %s\n' "$command" >&2
    exit 2
  }
done
command -v kwin_wayland >/dev/null 2>&1 || {
  printf 'background capture requires kwin_wayland --virtual (invisible compositor host); it is not installed\n' >&2
  exit 2
}
mkdir -p "$RUN_DIR" "$OUT_DIR"
chmod 700 "$RUNTIME_DIR"

# --------------------------------------------------------- scenario matrix --
SCENARIO_FILTER="${INFILTRATOR_CAPTURE_SCENARIOS:-${1:-}}"
MATRIX="$MATRIX_SRC"
PUBLISH_CORPUS=1
if [ -n "$SCENARIO_FILTER" ]; then
  PUBLISH_CORPUS=0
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

SHAPES="$(python3 - <<'PY'
import json, pathlib
document = json.loads(
    pathlib.Path("crates/infiltrator-contract/assets/page-structure.json").read_text(encoding="utf-8")
)
print(" ".join(sorted(entry["slug"] for entry in document["slugs"])))
PY
)"

FEATURES="$(python3 - <<'PY'
import pathlib, sys
sys.path.insert(0, str(pathlib.Path("scripts/parity").resolve()))
import generate_unified_matrix as matrix
print(" ".join(sorted(feature[0] for feature in matrix.parse_features())))
PY
)"

# A row is `name page shape skin window_size interaction sidebar_expansion traffic_audit connection_view_mode connection_columns`:
# the surface's route, the contract page shape the frame is judged by, the
# parity interaction fixture it opens (empty for a plain page), and the owner
# sidebar preference it publishes (empty for everything but the two rows the
# rig owns itself. The last column names the traffic audit's own selection
# (`<range>:<dimension>`), empty meaning the reader's default. A shell-form
# receipt has no interaction; deriving one from the scenario name asked the demo
# to open a business the row never named, and the fixture panicked on it.
# The ninth column names the Connections morphology the frame asks the owner's
# readback for (`list` or `table`), empty meaning the owner's default. The
# tenth names the Connections columns the frame asks the owner's readback for
# (the contract's own wire column names, comma separated), empty meaning the
# owner's default column set.
awk -F '\t' 'NR > 1 && $1 != "" && NF != 10 {
  printf "invalid scenario row (expected 10 columns, found %d): %s\n", NF, $0 > "/dev/stderr"
  bad = 1
} END { exit bad + 0 }' "$MATRIX" || exit 2

while IFS=$'\t' read -r name page shape skin window_size interaction sidebar_expansion traffic_audit connection_view_mode connection_columns; do
  [ "$name" = name ] && continue
  [ -n "$name" ] || continue
  [ "$interaction" = "-" ] && interaction=""
  [ "$sidebar_expansion" = "-" ] && sidebar_expansion=""
  [ "$traffic_audit" = "-" ] && traffic_audit=""
  [ "$connection_view_mode" = "-" ] && connection_view_mode=""
  [ "$connection_columns" = "-" ] && connection_columns=""
  [[ "$window_size" =~ ^[0-9]+x[0-9]+$ ]] || {
    printf 'invalid scenario row (bad window_size): %s\n' "$name" >&2
    exit 2
  }
  case "$page" in
  overview | proxies | runtime | traffic | traffic-audit | rules | rules-providers | dns | profiles | profiles-grid | sync | editor | mixin | filter | settings | about | app_routing | doctor | connections | logs) ;;
  *)
    printf 'invalid scenario row (bad page): %s -> %s\n' "$name" "$page" >&2
    exit 2
    ;;
  esac
  case " $SHAPES " in
  *" $shape "*) ;;
  *)
    printf 'invalid scenario row (page shape the contract does not own): %s -> %s\n' \
      "$name" "$shape" >&2
    exit 2
    ;;
  esac
  case "$skin" in
  light | dark | forest | amoled) ;;
  *)
    printf 'invalid scenario row (bad skin): %s -> %s\n' "$name" "$skin" >&2
    exit 2
    ;;
  esac
  case "$sidebar_expansion" in
  "" | expanded | collapsed) ;;
  *)
    printf 'invalid scenario row (bad sidebar_expansion): %s -> %s\n' \
      "$name" "$sidebar_expansion" >&2
    exit 2
    ;;
  esac
  case "$connection_view_mode" in
  "" | list | table) ;;
  *)
    printf 'invalid scenario row (bad connection_view_mode): %s -> %s\n' \
      "$name" "$connection_view_mode" >&2
    exit 2
    ;;
  esac
  case "$connection_columns" in
  "") ;;
  *)
    if ! printf '%s' "$connection_columns" | grep -Eq '^[A-Za-z]+(,[A-Za-z]+)*$'; then
      printf 'invalid scenario row (bad connection_columns): %s -> %s\n' \
        "$name" "$connection_columns" >&2
      exit 2
    fi
    ;;
  esac
  case "$interaction" in
  "") ;;
  *)
    case " $FEATURES " in
    *" $interaction "*) ;;
    *)
      printf 'invalid scenario row (interaction is not a parity feature): %s -> %s\n' \
        "$name" "$interaction" >&2
      exit 2
      ;;
    esac
    ;;
  esac
done < <(awk -F '\t' 'BEGIN { OFS="\t" } { for (i = 1; i <= NF; i++) if ($i == "") $i = "-"; print }' "$MATRIX")

SCENARIO_COUNT="$(awk -F '\t' 'NR > 1 && $1 != "" { count += 1 } END { print count + 0 }' "$MATRIX")"
[ "$SCENARIO_COUNT" -gt 0 ] || {
  printf 'capture matrix is empty: %s\n' "$MATRIX" >&2
  exit 2
}
# A name-filtered run is diagnostic: it must never delete or overwrite the
# published corpus. A full canonical run publishes images first and its index
# last, so an interrupted batch cannot leave a truncated manifest behind.
if [ "$MATRIX" != "$MATRIX_SRC" ]; then
  PUBLISH_CORPUS=0
fi
if [ "$MATRIX_SRC" != "$CANONICAL_MATRIX" ]; then
  PUBLISH_CORPUS=0
fi

# ------------------------------------------------------------------- build --
SOURCE_FINGERPRINT="$(python3 scripts/parity/visual_receipts.py --fingerprint)"
printf 'build: cargo build --quiet -p infiltrator-iced --features capture-tools\n'
timeout --kill-after=10s 20m env TMPDIR="$BUILD_TMP" cargo build --quiet -p infiltrator-iced --features capture-tools
[ -x "$APP" ] || fail_hard "iced binary was not produced: $APP"
APP="$(python3 scripts/parity/product_build.py --surface iced --binary "$APP" --output "$RUN_DIR/product-build.json")"
BINARY_SHA256="$(sha256sum "$APP" | cut -d' ' -f1)"

# ----------------------------------------------------------------- receipt --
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
  printf 'app_id=%s\n' "$APP_ID"
  printf 'matrix=%s\n' "$MATRIX_SRC"
  printf 'scenario_count=%s\n' "$SCENARIO_COUNT"
  printf 'niri_host=kwin-wayland-virtual\n'
  printf 'command=bash scripts/capture-iced-matrix.sh\n'
} >"$METADATA"
# The manifest's `page` column is the contract page SHAPE the frame is judged
# by, not the route the surface opened: `space_utilization.py` reads it to pick
# the shape's density budget, and a route (`runtime`, `mixin`) is not a shape.
# The matrix carries both columns, so the selector stays in the run log.
printf 'scenario\tpage\tskin\trequested_window\tapp_pid\twindow_id\twidth\theight\tbytes\tsha256\tstatus\n' >"$MANIFEST"

# ------------------------------------------------------- niri config (KDL) --
cat >"$CONF" <<KDL
// Capture config: the app window floats so it keeps its requested
// INFILTRATOR_WINDOW_SIZE instead of being tiled/resized by the compositor.
// Both matches are kept because iced/winit has been observed to map windows
// with either the binary-name app_id or an empty one depending on version;
// the title is stable across locales ("Ice").
screenshot-path "$RUNTIME_DIR/shot.png"
hotkey-overlay {
    skip-at-startup
}
output "winit" {
    scale 1
    // The niri winit backend hard-codes its window at 1280x800, so the rig
    // hosts windows at most 800px tall.
}
layout {
    focus-ring {
        off
    }
    border {
        off
    }
    // niri's screenshot-window includes the window shadow in the view; turn it
    // off so the PNG is exactly the app's requested INFILTRATOR_WINDOW_SIZE.
    shadow {
        off
    }
}
window-rule {
    match app-id="$APP_ID"
    match title="^Ice\$"
    open-floating true
}
KDL
if ! validate_out="$(timeout 10s niri validate --config "$CONF" 2>&1)"; then
  printf '%s\n' "$validate_out" >&2
  fail_hard "generated niri config failed validation: $CONF"
fi

# ------------------------------------------------------------- capture host --
# The nested niri's winit backend needs *some* Wayland host. Using a private
# virtual KWin compositor keeps that host window invisible: it never maps on
# the operator's desktop, never takes focus, and cannot be seen at all. KWin
# runs in its own private XDG_RUNTIME_DIR and with WAYLAND_DISPLAY/DISPLAY
# cleared so it cannot reach any existing session.
start_capture_host() {
  KWIN_RUNTIME="$(mktemp -d /tmp/infiltrator-iced-kwin.XXXXXX)"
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

# -------------------------------------------------------- nested niri start --
# Niri connects to the virtual KWin host (so its own window is invisible) and
# serves the demo app plus the screenshot IPC from the private RUNTIME_DIR.
# DISPLAY is cleared so winit cannot fall back to any X11 server either.
XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$KWIN_DISPLAY" DISPLAY= \
  LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=niri=info \
  setsid timeout --foreground --kill-after=10s 50m niri --config "$CONF" \
  >"$RUN_DIR/niri.log" 2>&1 &
NIRI_PID=$!
NIRI_PGID="$(process_group "$NIRI_PID")"
[ "$NIRI_PGID" = "$NIRI_PID" ] || {
  printf 'BLOCKED (compositor): nested niri did not obtain a private process group\n' >&2
  exit 3
}

# Socket + IPC discovery: poll the private runtime dir; the niri log is the
# fallback source for both names.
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

# Require a responsive IPC and the scale-1 winit output before any scenario.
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
  [ -s "$RUN_DIR/niri-outputs-error.log" ] && {
    printf 'last niri msg error:\n' >&2
    cat "$RUN_DIR/niri-outputs-error.log" >&2
  }
  # Preserve the private runtime dir so the socket state stays inspectable.
  KEEP_RUNTIME=1
  exit 3
}
printf 'compositor: ready (wayland=%s ipc=%s)\n' "$NIRI_SOCK" "$NIRI_IPC"

# -------------------------------------------------------------- per scenario --
capture_one() {
  local name="$1" page="$2" shape="$3" skin="$4" window_size="$5"
  # Only this candidate's app child gets the extra owner preferences.
  local -a node_grid_env=()
  if [[ "$name" == proxies-node-grid-medium ]]; then
    [[ "$page" == proxies && "$skin" == forest && "$window_size" == 720x480 ]] || return 1
    node_grid_env=(env INFILTRATOR_CAPTURE_OUTBOUND_FIXTURE=shared INFILTRATOR_CAPTURE_OUTBOUND_LAYOUT=grid)
  fi
  # The interaction fixture is the matrix's business, not a guess derived from
  # the scenario name: a surface-owned row (the collapsed sidebar) opens no
  # interaction, and a name-derived guess made the fixture panic on it.
  local interaction="$6" sidebar_expansion="$7"
  # The traffic audit selection is a query the reader sends through the same
  # messages its controls send, so a row that names one proves the range and
  # the dimension really moved the picture; an empty column keeps the default.
  local traffic_audit="$8"
  # The Connections morphology is the owner's persisted readback, so a row
  # that names one proves the page really renders that morphology; an empty
  # column keeps the owner's default.
  local connection_view_mode="$9"
  # The Connections columns are the owner's persisted choice too, so a row that
  # names them proves the table renders exactly the columns the reader asked
  # for; an empty column keeps the owner's default column set.
  local connection_columns="${10}"
  # The app's marker names the ROUTE (`route_env_name`); scenario pages that
  # are route variants (mixin = editor + Mixin pane) wait on the route name.
  local marker_page="$page"
  [ "$marker_page" = "mixin" ] && marker_page="editor"
  [ "$marker_page" = "filter" ] && marker_page="editor"
  [ "$marker_page" = "rules-providers" ] && marker_page="rules"
  [ "$marker_page" = "traffic-audit" ] && marker_page="traffic"
  [ "$marker_page" = "profiles-grid" ] && marker_page="profiles"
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

  # Two attempts per scenario: the nested-Wayland session occasionally shows
  # late-session launch flakiness. Each attempt tears the previous app down
  # and starts clean; the manifest row is written exactly once from the final
  # attempt so the receipt always has one row per scenario.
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

    printf '  start %-22s page=%-8s shape=%-14s skin=%-5s window=%-8s sidebar=%s\n' \
      "$name" "$page" "$shape" "$skin" "$window_size" "${sidebar_expansion:-owner-default}"
    XDG_RUNTIME_DIR="$RUNTIME_DIR" WAYLAND_DISPLAY="$NIRI_SOCK" DISPLAY= \
      LIBGL_ALWAYS_SOFTWARE=1 \
      INFILTRATOR_DEMO=1 \
      INFILTRATOR_LANG="${INFILTRATOR_LANG:-zh-CN}" \
      INFILTRATOR_PAGE="$page" \
      INFILTRATOR_SCENARIO="$interaction" \
      INFILTRATOR_SKIN="$skin" \
      INFILTRATOR_SIDEBAR_EXPANSION="$sidebar_expansion" \
      INFILTRATOR_TRAFFIC_AUDIT="$traffic_audit" \
      INFILTRATOR_CONNECTION_VIEW_MODE="$connection_view_mode" \
      INFILTRATOR_CONNECTION_COLUMNS="$connection_columns" \
      INFILTRATOR_WINDOW_SIZE="$window_size" \
      INFILTRATOR_CAPTURE_MARKER="$marker" \
      "${node_grid_env[@]}" setsid "$APP" --demo >"$log" 2>&1 &
    APP_PID=$!
    APP_PGID="$(process_group "$APP_PID")"

    if [ "$APP_PGID" = "$APP_PID" ]; then
      # Window discovery first: bind to the exact spawned PID plus the observed
      # identity (title; app_id is empty for iced/winit but kept as an
      # alternative match), so the screenshot can never attach to a leftover
      # or foreign window. windows.json is kept per scenario as receipt.
      for _ in $(seq 1 "$WINDOW_TIMEOUT_ITERS"); do
        if niri_ipc -j windows >"$windows_tmp" 2>"$windows_error" \
          && jq -e --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" \
            'any(.[]; ((.pid | tostring) == $pid) and (.title == $title or .app_id == $app))' \
            "$windows_tmp" >/dev/null 2>&1 \
          && window_id="$(jq -r --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" \
            '.[] | select(((.pid | tostring) == $pid) and (.title == $title or .app_id == $app)) | .id' \
            "$windows_tmp" | head -1)" \
          && window_geometry_matches "$windows_tmp" "$APP_PID" "$window_id" "$exp_w" "$exp_h"; then
          mv "$windows_tmp" "$windows_json"
          window_ready=1
          break
        fi
        kill -0 "$APP_PID" 2>/dev/null || break
        sleep 0.25
      done

      # Readiness: the app appends "CAPTURE_READY page=... skin=..." to the
      # marker file after native redraws and GPU readback. No fixed sleeps.
      for _ in $(seq 1 "$MARKER_TIMEOUT_ITERS"); do
        if grep -q "CAPTURE_READY page=$marker_page skin=$skin" "$marker" 2>/dev/null; then
          marker_ready=1
          break
        fi
        kill -0 "$APP_PID" 2>/dev/null || break
        sleep 0.25
      done
    fi

    {
      printf 'app_pid=%s\n' "$APP_PID"
      printf 'window_id=%s\n' "$window_id"
      printf 'requested_window=%s\n' "$window_size"
      printf 'command=niri msg action screenshot-window --id %s --write-to-disk true --path %s\n' \
        "$window_id" "$image"
    } >"$action"

    # Re-verify the same window is still alive right before the screenshot,
    # then capture with a small retry budget.
    if [ "$window_ready" -eq 1 ] && [ "$marker_ready" -eq 1 ] \
      && kill -0 "$APP_PID" 2>/dev/null \
      && niri_ipc -j windows >"$windows_tmp" 2>/dev/null \
      && jq -e --arg app "$APP_ID" --arg title "$APP_TITLE" --arg pid "$APP_PID" --arg id "$window_id" \
        'any(.[]; ((.pid | tostring) == $pid) and (.title == $title or .app_id == $app) and ((.id | tostring) == $id))' \
        "$windows_tmp" >/dev/null 2>&1 \
      && window_geometry_matches "$windows_tmp" "$APP_PID" "$window_id" "$exp_w" "$exp_h"; then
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
          if python3 scripts/parity/rendered_frame.py "$image" "$marker" >>"$action" 2>&1; then
            action_status=ok
            break
          fi
        fi
        sleep 0.25
      done
    fi

    if [ "$action_status" = ok ]; then
      # Wait for niri to finish flushing the file, then verify the PNG receipt:
      # readable IHDR and exactly the requested window size (nested output
      # scale=1 makes logical == physical pixels). The size and digest come
      # from one settled read: breaking on the first size above the floor used
      # to hash an in-flight write, indexing bytes that no longer existed.
      local settled
      if settled="$(capture_settled_image "$image" 5000)"; then
        read -r bytes hash <<<"$settled"
      fi
      if [ "${bytes:-0}" -gt 5000 ] && dims="$(png_dims "$image")"; then
        read -r width height <<<"$dims"
        # The compositor window geometry, shell viewport and native readback
        # must all agree with the requested app viewport. The comparison above
        # and CaptureFrameGate::finish_capture_frame bind these three readings;
        # this manifest records the requested size beside the measured PNG.
        if [ "$width" -ne "$exp_w" ] || [ "$height" -ne "$exp_h" ]; then
          action_status="failed-dims ($width x $height, different from requested $window_size)"
        fi
      else
        action_status=failed
      fi
    fi

    case "$action_status" in
    ok) break ;;
    failed-dims*) break ;; # a wrong-size retry will not fix itself
    esac
    if ! kill -0 "$APP_PID" 2>/dev/null; then
      break # a crashed app will not do better on a retry
    fi
    attempt=$((attempt + 1))
  done

  # Give the failure a precise reason for the manifest and the operator.
  if [ "$action_status" != ok ] && [ "$action_status" != "failed-dims"* ]; then
    if [ "$window_ready" -eq 0 ]; then
      action_status="failed-window (no pid+identity match via niri IPC)"
    elif [ "$marker_ready" -eq 0 ]; then
      local readback=absent marker_state=absent
      if [ -s "$scenario_dir/rendered-frame.png" ]; then readback=present; fi
      if [ -s "$marker" ]; then marker_state=unmatched; fi
      printf '  diagnostic: native_readback=%s marker=%s\n' "$readback" "$marker_state" >&2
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
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$shape" "$skin" "$window_size" \
    "$APP_PID" "$window_id" "$width" "$height" "$bytes" "$hash" "$action_status" \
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
while IFS=$'\t' read -r name page shape skin window_size interaction sidebar_expansion traffic_audit connection_view_mode connection_columns; do
  [ "$name" = name ] && continue
  [ -n "$name" ] || continue
  [ "$interaction" = "-" ] && interaction=""
  [ "$sidebar_expansion" = "-" ] && sidebar_expansion=""
  [ "$traffic_audit" = "-" ] && traffic_audit=""
  [ "$connection_view_mode" = "-" ] && connection_view_mode=""
  [ "$connection_columns" = "-" ] && connection_columns=""
  if ! capture_one "$name" "$page" "$shape" "$skin" "$window_size" "$interaction" \
    "$sidebar_expansion" "$traffic_audit" "$connection_view_mode" "$connection_columns"; then
    FAILURES=$((FAILURES + 1))
    FAILED_NAMES="$FAILED_NAMES $name"
  fi
done < <(awk -F '\t' 'BEGIN { OFS="\t" } { for (i = 1; i <= NF; i++) if ($i == "") $i = "-"; print }' "$MATRIX")

# ----------------------------------------------------------------- summary --
ELAPSED=$(( $(date +%s) - START_EPOCH ))
if [ "$PUBLISH_CORPUS" -eq 0 ]; then
  printf 'diagnostic run: %d scenario(s) captured under %s; the published corpus and its index are untouched\n' \
    "$SCENARIO_COUNT" "$RUN_DIR"
  if [ "$FAILURES" -ne 0 ]; then
    printf 'CAPTURE MATRIX FAILED: %d/%d scenario(s) failed:%s\n' \
      "$FAILURES" "$SCENARIO_COUNT" "$FAILED_NAMES" >&2
    exit 1
  fi
  printf 'CAPTURE DIAGNOSTIC PASS: %d scenario(s) in %ds\n' "$SCENARIO_COUNT" "$ELAPSED"
  exit 0
fi
if [ "$FAILURES" -ne 0 ]; then
  printf 'CAPTURE MATRIX FAILED: %d/%d scenario(s) failed:%s\n' \
    "$FAILURES" "$SCENARIO_COUNT" "$FAILED_NAMES" >&2
  printf 'debug evidence retained at %s\n' "$RUN_DIR" >&2
  exit 1
fi
# Publication is a batch: images first, then the index they belong to, then the
# stale-pixel sweep. Nothing touches the published tree until the whole
# canonical run has produced every image it claims, so an interrupted or partly
# failed batch can never leave fresh pixels behind an index that predates them.
while IFS= read -r name; do
  [ -s "$RUN_DIR/$name/image.png" ] || fail_hard "ok scenario has no image to publish: $name"
  install -m 644 "$RUN_DIR/$name/image.png" "$OUT_DIR/$name.png"
done < <(awk -F '\t' 'NR > 1 && $11 == "ok" { print $1 }' "$MANIFEST")
install -m 644 "$MANIFEST" "$MANIFEST_PUBLISHED"
sweep_unindexed_pixels "$OUT_DIR" "$MANIFEST"

printf 'CAPTURE MATRIX PASS: %d scenario(s) in %ds -> %s\n' \
  "$SCENARIO_COUNT" "$ELAPSED" "$OUT_DIR"
printf 'manifest: %s (run evidence: %s, binary sha256 %s)\n' \
  "$MANIFEST_PUBLISHED" "$RUN_DIR" "$BINARY_SHA256"
