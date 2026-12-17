#!/usr/bin/env bash
# Foreign target machine evidence procedure for the environment-blocked board.
#
# Board group: todos/CODE_TODO_BLOCKED.md §五 "异构目标机与被禁平台 target"
# (5 entries: APPID-001.4, GAP-2.1, GAP-2.2, GAP-3.1, GAP-3.2).
#
# Two kinds of legs are involved:
#
#   * Local checks report their actual outcome (including skip/fail). Even a
#     successful local check does not demonstrate a foreign install or run.
#   * Legs that need a foreign target machine: the Windows installer must be
#     built and smoke-installed on Windows, the macOS bundle must be built,
#     signed and notarised on macOS, and the iOS target must be built with the
#     Apple toolchain. Those legs are recorded with the exact command to run
#     on the foreign machine; this script never claims them.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/blocked/lib.sh
. "$SCRIPT_DIR/lib.sh"

BLOCKED_SCRIPT="foreign-target-evidence"
DRY_RUN=0
SKIP_CROSS=0
SKIP_ANDROID=0

usage() {
    cat <<'EOF'
usage: bash scripts/blocked/foreign-target-evidence.sh [--dry-run] [--strict]
                                                        [--skip-cross-check]
                                                        [--skip-android-check]

  --dry-run             validate everything this machine can validate and
                        record the foreign legs with their exact commands
  --skip-cross-check    do not run scripts/cross-check.sh (aarch64 desktop legs)
  --skip-android-check  do not run scripts/android-check.sh (aarch64 Android legs)

Exit codes: 0 = local steps passed, 1 = real defect, 2 = environment missing.
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --dry-run)
            DRY_RUN=1
            ;;
        --skip-cross-check)
            SKIP_CROSS=1
            ;;
        --skip-android-check)
            SKIP_ANDROID=1
            ;;
        --strict)
            BLOCKED_STRICT=1
            ;;
        --help | -h)
            usage
            exit 0
            ;;
        *)
            printf 'unknown argument: %s\n' "$1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

cd "$REPO_ROOT"
blocked_evidence_dir "$BLOCKED_SCRIPT" >/dev/null
EVIDENCE="$BLOCKED_EVIDENCE_DIR"

blocked_step "blocked-board coverage preflight"
blocked_coverage_preflight || true

blocked_step "Apple CI deferral policy (GAP-2.2 / GAP-3.2)"
# The deferral guard is the single source of truth for the Apple policy; this
# procedure only reports its verdict.
if blocked_run "apple-ci-deferral-guard.py" \
    python3 scripts/quality/apple-ci-deferral-guard.py; then
    blocked_ok "the Apple CI deferral is in force: no macOS runner and no Apple target is scheduled"
else
    blocked_fail "the Apple CI deferral guard failed: an Apple runner or target is scheduled"
fi

blocked_step "packaging templates (NSIS / DMG / AppImage / deb)"
blocked_run "verify-packaging.py" python3 scripts/quality/verify-packaging.py || true

blocked_step "release build targets and product identity"
blocked_run "release-build-target-guard.py" \
    python3 scripts/quality/release-build-target-guard.py || true
blocked_run "android-product-identity-guard.py" \
    python3 scripts/quality/android-product-identity-guard.py || true

blocked_step "aarch64 desktop cross-check legs on this machine"
if [ "$SKIP_CROSS" -eq 1 ]; then
    blocked_skip "scripts/cross-check.sh (--skip-cross-check)"
else
    blocked_run "cross-check.sh (aarch64-unknown-linux-gnu, aarch64-pc-windows-msvc)" \
        bash scripts/cross-check.sh || true
fi

blocked_step "aarch64 Android cross-check legs on this machine"
if [ "$SKIP_ANDROID" -eq 1 ]; then
    blocked_skip "scripts/android-check.sh (--skip-android-check)"
else
    blocked_run "android-check.sh (aarch64-linux-android, x86_64-linux-android)" \
        bash scripts/android-check.sh || true
fi

blocked_step "foreign target legs and their exact commands"
LEGS="$EVIDENCE/foreign-legs.md"
VERSION="$(blocked_identity version.name)"
desktop_ids="$(blocked_identity desktop.products)"
android_ids="$(blocked_identity android.products)"
{
    cat <<'HEADER'
# Foreign target legs

These are instructions, not receipts. Foreign builds, devices, installation and signing are **not run by this script**.
Run from the repository root on the indicated host with its toolchain. An artifact is not runtime evidence.

| Board entry | Host | Required next step |
| --- | --- | --- |
HEADER
    IFS=, read -ra desktop_products <<< "$desktop_ids"
    for product in "${desktop_products[@]}"; do
        binary="$(blocked_identity "desktop.$product.binary_name")"
        installer="$(blocked_identity "desktop.$product.windows_installer_prefix")-x86_64.exe"
        bundle="$(blocked_identity "desktop.$product.macos_app_dir")"
        prefix="$(blocked_identity "desktop.$product.release_artifact_prefix")"
        printf '| APPID-001.4 | Windows x86_64 (%s) | `cargo build --locked --release --target x86_64-pc-windows-msvc -p %s --bin %s` then `bash packaging/windows/nsis/build-nsis.sh %s %s target/x86_64-pc-windows-msvc/release/%s.exe dist/%s` |\n' \
            "$product" "$binary" "$binary" "$product" "$VERSION" "$binary" "$installer"
        printf '| APPID-001.4 | Windows ARM64 (%s) | `cargo build --locked --release --target aarch64-pc-windows-msvc -p %s --bin %s`; the x64 installer is not an ARM64 installer. |\n' "$product" "$binary" "$binary"
        printf '| GAP-2.1 | Windows x86_64 (%s) | On an approved test system use `dist/%s`; observe install/start/tray and use the installed product’s own uninstaller. Record actual outcomes separately. |\n' "$product" "$installer"
        printf '| GAP-2.2 | macOS ARM64 (%s) | `cargo build --locked --release --target aarch64-apple-darwin -p %s --bin %s`; this builds a binary, not an app bundle. |\n' "$product" "$binary" "$binary"
        printf '| GAP-2.2 | macOS ARM64 (%s) | Once the matching app bundle exists, `APP_PRODUCT=%s bash packaging/macos/create-dmg.sh dist/%s-macOS.dmg "dist/%s"`; signing and notarization require a separate authorized macOS host and identity. |\n' "$product" "$product" "$prefix" "$bundle"
    done
    IFS=, read -ra android_products <<< "$android_ids"
    for product in "${android_products[@]}"; do
        app_id="$(blocked_identity "$product.application_id")"
        initial="$(printf '%s' "${product:0:1}" | tr '[:lower:]' '[:upper:]')"
        printf '| GAP-3.1 | Android build host (%s) | `(cd android && ./gradlew :app:assemble%sRelease)`; inspect the APK identity against `%s`. A local build does not establish identity, device behavior or VPN traffic. |\n' \
            "$product" "$initial${product:1}" "$app_id"
    done
    cat <<'FOOTER'
| GAP-3.2 | iOS ARM64 | On an approved Apple toolchain, `cargo build --locked --release --target aarch64-apple-ios -p infiltrator-ios` is a library build, not an iOS app or Packet Tunnel extension. A native host, entitlements and target verification are separate prerequisites. |

## Local checks from this invocation

OK/FAIL/SKIP below are the checks actually run (or skipped) here. They do not close any foreign target leg.
FOOTER
    for item in "${BLOCKED_RESULTS[@]}"; do
        printf -- '- **%s**: %s\n' "${item%%|*}" "${item#*|}"
    done
} > "$LEGS"
blocked_ok "foreign leg table written to ${LEGS#"$REPO_ROOT"/}"

blocked_step "what still needs the environment"
blocked_pending "a Windows target machine for the NSIS build and the install/tray/TUN/uninstall smoke (APPID-001.4, GAP-2.1)"
blocked_pending "a macOS target machine and the Apple CI deferral decision for the bundle, signing and notarisation (GAP-2.2)"
blocked_pending "the Apple target unblocking decision and the macOS toolchain for the aarch64-apple-ios build (GAP-3.2)"
blocked_pending "matching NSH and Slint release APK identity evidence, distinct from target-device evidence (GAP-3.1)"

blocked_finish
exit $?
