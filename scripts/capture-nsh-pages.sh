#!/usr/bin/env bash
# Headless Wayland full-page real-pixel capture for MusicFrog NSH.
# Uses the same isolated `kwin_wayland --virtual` + nested `niri` stack as
# `scripts/capture-slint-matrix.sh` so the operator's live desktop is untouched
# and every PNG contains real GTK4 pixels bound to the exact app window.
#
# Usage:
#   bash scripts/capture-nsh-matrix.sh                       # all 18 routes (dark, 1180x780)
#   INFILTRATOR_CAPTURE_SCENARIOS=overview-dark,proxies-dark bash scripts/capture-nsh-matrix.sh
#   INFILTRATOR_NSH_CAPTURE_SIZE=720x480 bash scripts/capture-nsh-matrix.sh
#   INFILTRATOR_SKIP_BUILD=1 bash scripts/capture-nsh-matrix.sh
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$REPO/target}"
BIN="$TARGET_DIR/debug/examples/native_full_page_capture"
SKIN="${INFILTRATOR_NSH_CAPTURE_SKIN:-dark}"
SIZE="${INFILTRATOR_NSH_CAPTURE_SIZE:-1180x780}"
LANG_PREF="${INFILTRATOR_NSH_CAPTURE_LANG:-zh-CN}"
SETTLE_SECONDS="${INFILTRATOR_NSH_SETTLE_SECONDS:-1.2}"
APP_ID="com.musicfrog.capture.nsh"

ALL_ROUTES=(
  overview proxies profiles rules connections logs traffic dns doctor
  app-routing sync settings tools about disclaimer licenses editor runtime
)

for tool in kwin_wayland niri python3; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "missing required tool: $tool" >&2
    exit 3
  fi
done

if [[ "${INFILTRATOR_SKIP_BUILD:-0}" != "1" ]]; then
  echo "[nsh-capture] building native_full_page_capture (feature: capture-tools)..."
  cargo build --locked -p infiltrator-nsh --features capture-tools --example native_full_page_capture
fi

if [[ ! -x "$BIN" ]]; then
  echo "capture binary not found: $BIN" >&2
  exit 1
fi

W="${SIZE%x*}"
H="${SIZE#*x}"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
OUT_ROOT="${INFILTRATOR_CAPTURE_OUT_DIR:-$REPO/.evidence/captures/nsh/$STAMP}"
mkdir -p "$OUT_ROOT"
MANIFEST="$OUT_ROOT/capture-manifest.tsv"
printf 'scenario\tpage\tskin\trequested_window\twidth\theight\tbytes\tsha256\tstatus\n' > "$MANIFEST"

declare -a SELECTED=()
if [[ -n "${INFILTRATOR_CAPTURE_SCENARIOS:-}" ]]; then
  IFS=',' read -r -a RAW <<< "$INFILTRATOR_CAPTURE_SCENARIOS"
  for item in "${RAW[@]}"; do
    SELECTED+=("$item")
  done
else
  for route in "${ALL_ROUTES[@]}"; do
    SELECTED+=("${route}-${SKIN}")
  done
fi

KWIN_RUNTIME="$(mktemp -d /tmp/infiltrator-nsh-kwin.XXXXXX)"
NIRI_RUNTIME="$(mktemp -d /tmp/infiltrator-nsh-niri.XXXXXX)"
chmod 700 "$KWIN_RUNTIME" "$NIRI_RUNTIME"
KWIN_DISPLAY="$KWIN_RUNTIME/wayland-outer"
CONF="$OUT_ROOT/niri-capture.kdl"
SHOT_PATH="$NIRI_RUNTIME/shot.png"

KWIN_PID=""
NIRI_PID=""
NIRI_IPC=""
NIRI_SOCK=""

cleanup() {
  if [[ -n "$NIRI_IPC" && -S "$NIRI_IPC" ]]; then
    NIRI_SOCKET="$NIRI_IPC" timeout 2s niri msg action quit >/dev/null 2>&1 || true
  fi
  if [[ -n "$NIRI_PID" ]]; then
    kill "$NIRI_PID" >/dev/null 2>&1 || true
    wait "$NIRI_PID" >/dev/null 2>&1 || true
  fi
  if [[ -n "$KWIN_PID" ]]; then
    kill "$KWIN_PID" >/dev/null 2>&1 || true
    wait "$KWIN_PID" >/dev/null 2>&1 || true
  fi
  rm -rf "$KWIN_RUNTIME" "$NIRI_RUNTIME"
}
trap cleanup EXIT

cat >"$CONF" <<KDL
screenshot-path "$SHOT_PATH"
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
    open-floating true
    default-column-width { fixed $W; }
    default-window-height { fixed $H; }
}
KDL
niri validate --config "$CONF" >/dev/null

HOST_W=$((W > 1440 ? W + 64 : 1440))
HOST_H=$((H > 1000 ? H + 64 : 1000))
XDG_RUNTIME_DIR="$KWIN_RUNTIME" WAYLAND_DISPLAY= DISPLAY= \
  QT_QPA_PLATFORM=wayland setsid kwin_wayland --virtual \
  --socket=wayland-outer --width="$HOST_W" --height="$HOST_H" \
  --scale=1 --no-global-shortcuts --no-lockscreen \
  >"$OUT_ROOT/kwin-wayland.log" 2>&1 &
KWIN_PID=$!

for _ in $(seq 1 60); do
  [[ -S "$KWIN_DISPLAY" ]] && break
  sleep 0.1
done
if [[ ! -S "$KWIN_DISPLAY" ]]; then
  echo "virtual kwin_wayland failed to start; see $OUT_ROOT/kwin-wayland.log" >&2
  exit 3
fi

XDG_RUNTIME_DIR="$NIRI_RUNTIME" WAYLAND_DISPLAY="$KWIN_DISPLAY" DISPLAY= \
  RUST_LOG=niri=info setsid niri --config "$CONF" \
  >"$OUT_ROOT/niri.log" 2>&1 &
NIRI_PID=$!

for _ in $(seq 1 60); do
  kill -0 "$NIRI_PID" 2>/dev/null || break
  NIRI_SOCK="$(find "$NIRI_RUNTIME" -maxdepth 1 -type s -name 'wayland-[0-9]*' -printf '%f\n' -quit 2>/dev/null || true)"
  NIRI_IPC="$(find "$NIRI_RUNTIME" -maxdepth 1 -type s -name 'niri.*.sock' -print -quit 2>/dev/null || true)"
  if [[ -n "$NIRI_SOCK" && -S "$NIRI_RUNTIME/$NIRI_SOCK" && -n "$NIRI_IPC" ]]; then
    break
  fi
  sleep 0.15
done
if [[ -z "$NIRI_SOCK" || -z "$NIRI_IPC" ]]; then
  echo "nested niri failed to start; see $OUT_ROOT/niri.log" >&2
  exit 3
fi

FAILURES=0
for scenario in "${SELECTED[@]}"; do
  page="${scenario%-"$SKIN"}"
  sc_dir="$OUT_ROOT/$scenario"
  mkdir -p "$sc_dir"
  png="$sc_dir/image.png"
  rm -f "$SHOT_PATH"

  XDG_RUNTIME_DIR="$NIRI_RUNTIME" \
  WAYLAND_DISPLAY="$NIRI_SOCK" \
  GDK_BACKEND=wayland \
  GSK_RENDERER=cairo \
  INFILTRATOR_NSH_CAPTURE_ROUTE="$page" \
  INFILTRATOR_NSH_CAPTURE_SKIN="$SKIN" \
  INFILTRATOR_NSH_CAPTURE_SIZE="$SIZE" \
  INFILTRATOR_NSH_CAPTURE_LANG="$LANG_PREF" \
  "$BIN" >"$sc_dir/app.log" 2>&1 &
  APP_PID=$!

  WIN_ID=""
  for _ in $(seq 1 50); do
    kill -0 "$APP_PID" 2>/dev/null || break
    WIN_ID="$(NIRI_SOCKET="$NIRI_IPC" niri msg --json windows 2>/dev/null | python3 -c '
import json, sys
app_id = sys.argv[1]
try:
    wins = json.load(sys.stdin)
except Exception:
    sys.exit(0)
for w in wins:
    if w.get("app_id") == app_id:
        print(w.get("id", ""))
        break
' "$APP_ID" || true)"
    [[ -n "$WIN_ID" ]] && break
    sleep 0.1
  done

  status="ok"
  if [[ -z "$WIN_ID" ]]; then
    status="failed"
    FAILURES=$((FAILURES + 1))
  else
    NIRI_SOCKET="$NIRI_IPC" niri msg action focus-window --id "$WIN_ID" >/dev/null 2>&1 || true
    sleep "$SETTLE_SECONDS"
    NIRI_SOCKET="$NIRI_IPC" niri msg action screenshot-window --id "$WIN_ID" --write-to-disk true >/dev/null 2>&1 || true
    for _ in $(seq 1 30); do
      [[ -s "$SHOT_PATH" ]] && break
      sleep 0.1
    done
    if [[ -s "$SHOT_PATH" ]]; then
      mv "$SHOT_PATH" "$png"
    else
      status="failed"
      FAILURES=$((FAILURES + 1))
    fi
  fi

  kill "$APP_PID" >/dev/null 2>&1 || true
  wait "$APP_PID" >/dev/null 2>&1 || true

  if [[ "$status" == "ok" && -s "$png" ]]; then
    meta="$(python3 - "$png" <<'PY'
import hashlib, struct, sys
from pathlib import Path
p = Path(sys.argv[1])
b = p.read_bytes()
w, h = struct.unpack(">II", b[16:24])
print(f"{w}\t{h}\t{len(b)}\t{hashlib.sha256(b).hexdigest()}")
PY
)"
    printf '%s\t%s\t%s\t%s\t%s\tok\n' "$scenario" "$page" "$SKIN" "$SIZE" "$meta" >> "$MANIFEST"
    echo "[nsh-capture] OK  $scenario ($SIZE) -> $png"
  else
    printf '%s\t%s\t%s\t%s\t0\t0\t0\t\tfailed\n' "$scenario" "$page" "$SKIN" "$SIZE" >> "$MANIFEST"
    echo "[nsh-capture] ERR $scenario" >&2
  fi
done

echo "[nsh-capture] batch: $OUT_ROOT (manifest: $MANIFEST, failures: $FAILURES)"
exit "$FAILURES"
