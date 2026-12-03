#!/usr/bin/env bash
# Linux TUN typed probe for the 0.70 target leg.
#
# Exit codes
# ----------
# 0  the probe produced a typed result (including every terminal failure)
# 1  the probe could not produce a trustworthy result
# 2  a usage error
#
# Usage
# -----
#   scripts/linux-tun-probe.sh [--self-test]
#   scripts/linux-tun-probe.sh [--binary PATH] [--summary-file PATH]
#
# Results: Proven, PermissionRequired, Unsupported, ExternalTunConflict.
# Only Proven means TUN takeover was observed: locked binary digest, the
# required file capabilities, a controller PATCH of tun.enable=true and a
# controller readback of tun.enable=true must all hold. Capability presence
# alone never proves TUN takeover. Every other result is terminal; this
# script never retries through pkexec or changes host capabilities.
set -Eeuo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$script_dir/.." && pwd)"
asset_lock="$repo_root/packaging/mihomo-assets.json"
summary_file=""
binary_override=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --self-test)
            exec python3 "$script_dir/linux-tun-probe.py" --self-test
            ;;
        --binary)
            shift
            binary_override="${1:-}"
            ;;
        --summary-file)
            shift
            summary_file="${1:-}"
            ;;
        *)
            printf '[FAIL] usage: %s [--self-test] [--binary PATH] [--summary-file PATH]\n' \
                "${BASH_SOURCE[0]}" >&2
            exit 2
            ;;
    esac
    shift
done

if [[ -z "$binary_override" ]]; then
    binary_override="${MIHOMO_REAL_BINARY:-$repo_root/vendor/mihomo-linux-amd64}"
fi

args=(
    --repo-root "$repo_root"
    --asset-lock "$asset_lock"
    --binary "$binary_override"
)
if [[ -n "$summary_file" ]]; then
    args+=(--summary-file "$summary_file")
fi
exec python3 "$script_dir/linux-tun-probe.py" "${args[@]}"
