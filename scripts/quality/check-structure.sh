#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# The structure gate is the only executor of every mandatory standard in this
# repository, so its own reachability is a product fact (GATERUN-001).
#
# It used to run under `set -e` as a flat list of 193 legs: the first leg that
# returned non-zero aborted the whole script, and every leg after it silently
# never executed - locally or in `main-gate.yml`. That is how a user-visible
# defect (`I18NNAV-001`, red `i18n-guard --mode enforce` at line ~113) survived
# 121 batches while the gate itself was reported as "one known red leg".
#
# The runner below is therefore **collecting**: every leg runs, its exit status
# and first failure signature are recorded, and the batch is summarised once at
# the end. The gate still exits non-zero when any leg fails - a red standard is
# never downgraded to green - but `scripts/quality/structure_gate_ledger.json`
# must declare each currently-red leg with an owner and a written reason, so a
# new red leg cannot hide behind an old one and a repaired declaration cannot
# go stale. `structure-gate-guard.py` proves this file keeps that shape.
# ---------------------------------------------------------------------------
set -uo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root"

GATE_LEDGER="scripts/quality/structure_gate_ledger.json"
GATE_LOG_DIR="$(mktemp -d "${TMPDIR:-/tmp}/structure-gate.XXXXXX")"
trap 'rm -rf "$GATE_LOG_DIR"' EXIT

GATE_INDEX=0
FAILED_LEGS=0

GATE_SKIPS="$GATE_LOG_DIR/skips.tsv"
: > "$GATE_SKIPS"
SKIPPED_LEGS=0
GATE_FAILURES="$GATE_LOG_DIR/failures.tsv"
: > "$GATE_FAILURES"

# A leg whose facts live in a tree-dependent place (a git-ignored capture run, or
# a build artefact a no-compilation workflow never produces) has nothing to judge
# in one of the two trees. Skipping is a third outcome - neither a pass nor a
# failure - and only the leg itself may call it, because only the leg knows which
# half of its own standard still had facts: the dock guard, say, judges theme and
# contract source everywhere and only its pixel receipt may go unjudged. The
# collector records the verdict the leg states, using the leg's own sentence as
# the reason; structure_gate_ownership.py owns the code and the list of legs
# entitled to use it, and the reconciler checks the two agree.
GATE_SKIP_CODE="$(python3 scripts/quality/structure_gate_ownership.py --skip-code)"

gate() {
  local name log rc signature reason started elapsed
  name="$(printf '%q ' "$@")"
  name="${name% }"
  GATE_INDEX=$((GATE_INDEX + 1))
  log="$GATE_LOG_DIR/$GATE_INDEX.log"
  started="$(date +%s)"
  # The leg's own output stays on stdout, exactly as before; the marker line is
  # appended so the exit status survives the pipeline.
  { "$@" 2>&1; echo "__gate_rc__$?"; } | tee "$log" | { grep -v '^__gate_rc__[0-9]*$' || true; }
  elapsed=$(( $(date +%s) - started ))
  # A leg that takes minutes is a defect in the leg, not patience: report it
  # loudly so a quadratic scan cannot silently turn the structure gate into a
  # never-finishing job.
  if [ "$elapsed" -gt 5 ]; then
    printf 'structure gate: SLOW leg %ss: %s\n' "$elapsed" "$name" >&2
  fi
  rc="$(sed -n 's/^__gate_rc__\([0-9]*\)$/\1/p' "$log" | tail -n 1)"
  if [ "${rc:-missing}" = "$GATE_SKIP_CODE" ]; then
    # The leg read its own tree and found no facts. Honour that as a skip: it is
    # honest, it is never a pass, and the reason is the leg's own words.
    SKIPPED_LEGS=$((SKIPPED_LEGS + 1))
    reason="$(grep -m 1 -i 'skipped' "$log" || true)"
    printf 'c%s\t%s\t%s\n' "$GATE_INDEX" "$name" "${reason:0:200}" >> "$GATE_SKIPS"
    printf 'structure gate: skipped %s (%s)\n' "$name" "${reason:0:200}" >&2
  elif [ "${rc:-missing}" != "0" ]; then
    FAILED_LEGS=$((FAILED_LEGS + 1))
    signature="$(grep -m 1 -Ei 'violation|failed|error|missing|stale|not pruned|panic' "$log" || true)"
    printf 'c%s\t%s\t%s\n' "$GATE_INDEX" "$name" "${signature:0:200}" >> "$GATE_FAILURES"
  fi
}

gate bash scripts/check-test-policy.sh
gate python3 scripts/quality/import-guard.py --self-test
gate python3 scripts/quality/import-guard.py --mode enforce
# Formatting is a Rust-source-wide standard, and until REL-0702 the only place
# that ran it was CI: a regression passed every local guard and turned
# `main-gate.yml` red first. It sits here with the other cheap source gates, so
# a drifted file is named in seconds instead of behind the pixel legs.
gate cargo fmt --all -- --check
gate python3 scripts/quality/slint-source-import-guard.py
gate python3 scripts/quality/slint-syntax-guard.py --self-test
gate python3 scripts/quality/slint-syntax-guard.py --mode enforce
gate python3 scripts/quality/product-version-guard.py --self-test
gate python3 scripts/quality/product-version-guard.py --mode enforce
gate python3 scripts/quality/slint-typography-role-guard.py --self-test
gate python3 scripts/quality/slint-typography-role-guard.py --mode enforce
gate python3 scripts/quality/slint-dead-input-guard.py --self-test
gate python3 scripts/quality/slint-dead-input-guard.py --mode enforce
gate python3 scripts/quality/core-boundary-guard.py --mode enforce
gate python3 scripts/quality/adapter-operation-declarations-guard.py
gate python3 scripts/quality/workspace-pin-guard.py --mode enforce
# The current UI products are GTK-backed NSH and Slint. Enforce both
# registered product identities and the binary staging contract.
gate python3 scripts/preflight_nsh_bundle.py
gate python3 -m unittest discover -s scripts/packaging_tests
# 带宽算术唯一律（最宽带只有一个 owner）的执行器随共享包 zhuge-ui-core 一起发布；
# 此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
gate python3 scripts/quality/band_arithmetic_gate.py \
  --root crates \
  --baseline scripts/quality/band_arithmetic_ratchet.json
gate python3 scripts/quality/test_band_arithmetic_gate.py
# 区间归一化唯一律（进入单位区间的投影只有一个 owner）的执行器随共享包 zhuge-ui-core
# 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
gate python3 scripts/quality/interval_normalization_gate.py \
  --root crates \
  --baseline scripts/quality/interval_normalization_ratchet.json
gate python3 scripts/quality/test_interval_normalization_gate.py
# 标量混合唯一律（`A + (B - A) * t` 只有一个 owner）的执行器随共享包 zhuge-ui-core
# 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
gate python3 scripts/quality/scalar_mix_gate.py \
  --root crates \
  --baseline scripts/quality/scalar_mix_ratchet.json
gate python3 scripts/quality/test_scalar_mix_gate.py
# 缓动斜坡与 Bézier 求解唯一律（`smoothstep` 形状与「按进度解曲线参数」各只有一个 owner）的执行器
# 随共享包 zhuge-ui-core 一起发布；此处是同一份文件的拷贝，台账记录其摘要，改动必须同步。
gate python3 scripts/quality/easing_owner_gate.py \
  --root crates \
  --baseline scripts/quality/easing_owner_ratchet.json
gate python3 scripts/quality/test_easing_owner_gate.py
gate python3 scripts/quality/line-guard.py --self-test
gate python3 scripts/quality/line-guard.py --mode enforce
gate python3 scripts/quality/line-budget-integrity-guard.py --self-test
gate python3 scripts/quality/line-budget-integrity-guard.py --mode enforce
gate python3 scripts/quality/kt-line-guard.py --self-test
gate python3 scripts/quality/kt-line-guard.py --mode enforce
gate python3 scripts/quality/doc-governance-guard.py --self-test
gate python3 scripts/quality/doc-governance-guard.py --mode enforce
gate python3 scripts/quality/test-layout-guard.py --mode enforce
gate python3 scripts/quality/mod-rs-guard.py --self-test
gate python3 scripts/quality/mod-rs-guard.py --mode enforce
gate python3 scripts/quality/typed-state-guard.py --self-test
gate python3 scripts/quality/typed-state-guard.py --mode enforce
gate python3 scripts/quality/screenshot-identity-guard.py --self-test
gate python3 scripts/quality/screenshot-identity-guard.py --mode enforce
gate python3 scripts/quality/receipt-freshness-guard.py --self-test
gate python3 scripts/quality/receipt-freshness-guard.py --mode enforce
gate python3 scripts/quality/capture-corpus-integrity-guard.py --self-test
gate python3 scripts/quality/capture-corpus-integrity-guard.py --mode enforce
gate python3 scripts/quality/todo-status-freshness-guard.py --self-test
gate python3 scripts/quality/todo-status-freshness-guard.py --mode enforce
gate python3 scripts/quality/todo-points-census.py --self-test
gate python3 scripts/quality/todo-points-census.py --mode enforce
gate python3 scripts/quality/todo-governance-guard.py --self-test
gate python3 scripts/quality/todo-governance-guard.py --mode enforce
gate python3 scripts/quality/retired-surface-guard.py
gate python3 -m unittest discover -s scripts/quality/tests -p 'test_easing_owner_tests_mutation.py'
gate python3 scripts/quality/lurker-neutrality-guard.py --self-test
gate python3 scripts/quality/lurker-neutrality-guard.py
gate python3 scripts/quality/publish-order-guard.py --self-test
gate python3 scripts/quality/publish-order-guard.py
gate python3 scripts/quality/rustdoc-guard.py --self-test
gate python3 scripts/quality/rustdoc-guard.py --mode structure
gate python3 scripts/quality/rustdoc-guard.py --mode docs
gate python3 scripts/quality/neutral-release-guard.py --self-test
gate python3 scripts/quality/neutral-release-guard.py --mode structure
gate python3 scripts/quality/closure-questions-guard.py --self-test
gate python3 scripts/quality/closure-questions-guard.py
gate python3 scripts/quality/android-ui-dependency-guard.py --self-test
gate python3 scripts/quality/android-ui-dependency-guard.py
gate python3 scripts/quality/mobile-cfg-discipline-guard.py --self-test
gate python3 scripts/quality/mobile-cfg-discipline-guard.py --mode enforce
# 公共 IP 探针律法：dispatch / owner / SurfaceReader 三者必须形成真实状态闭环。
gate python3 scripts/quality/public-ip-probe-owner-guard.py --self-test
gate python3 scripts/quality/public-ip-probe-owner-guard.py --mode enforce
gate python3 scripts/quality/android-owner-client-guard.py --self-test
gate python3 scripts/quality/android-owner-client-guard.py
gate python3 scripts/quality/android-vpn-lifecycle-guard.py --self-test
gate python3 scripts/quality/android-vpn-lifecycle-guard.py
gate python3 scripts/quality/android-manifest-contract-guard.py
gate python3 scripts/quality/android-architecture-redline-guard.py --self-test
gate python3 scripts/quality/android-architecture-redline-guard.py --mode enforce
gate python3 scripts/quality/android-so-combination-guard.py --self-test
gate python3 scripts/quality/android-so-combination-guard.py
gate python3 scripts/quality/real-process-evidence-guard.py --self-test
gate python3 scripts/quality/real-process-evidence-guard.py
gate python3 scripts/quality/android-interaction-receipt-guard.py --self-test
gate python3 scripts/quality/android-interaction-receipt-guard.py --mode enforce
gate python3 scripts/quality/verify-packaging.py
gate python3 -m unittest discover -s scripts/packaging_tests -p 'test_*.py'
gate python3 -m unittest discover -s scripts/quality/tests -p 'test_*.py'
gate python3 -m unittest discover -s scripts/quality/tests -p 'test_slint_mobile_chrome_guard.py'
gate python3 scripts/quality/i18n-guard.py --mode enforce
gate python3 scripts/quality/design-resource-authority.py --self-test
gate python3 scripts/quality/design-resource-authority.py --skip-exporter
gate python3 scripts/quality/shared-copy-guard.py --mode enforce
gate python3 scripts/quality/shared-copy-guard.py --self-test
gate python3 scripts/quality/scrollbar-contract-guard.py --mode enforce
gate python3 scripts/quality/scrollbar-contract-guard.py --self-test
gate python3 scripts/quality/slint-mobile-chrome-guard.py --mode enforce
gate python3 scripts/quality/slint-mobile-chrome-guard.py --self-test
gate python3 scripts/quality/core-session-guard.py --mode enforce
gate python3 scripts/quality/core-session-guard.py --self-test
gate python3 scripts/quality/slint-fact-row-guard.py --mode enforce
gate python3 scripts/quality/slint-fact-row-guard.py --self-test
gate python3 scripts/quality/slint-padding-guard.py --mode enforce
gate python3 scripts/quality/slint-padding-guard.py --self-test
gate python3 scripts/quality/slint-dock-material-guard.py --mode enforce
gate python3 scripts/quality/slint-dock-material-guard.py --self-test
gate python3 scripts/quality/slint-surface-ladder-guard.py --mode enforce
gate python3 scripts/quality/slint-surface-ladder-guard.py --self-test
gate python3 scripts/quality/slint-viewport-tier-guard.py --mode enforce
gate python3 scripts/quality/slint-viewport-tier-guard.py --self-test
gate python3 scripts/quality/slint-list-page-guard.py --mode enforce
gate python3 scripts/quality/slint-list-page-guard.py --self-test
# The NSH surface's own guards: the same rules the Slint legs above hold,
# read from the NSH source tree and the shared contract.
gate python3 scripts/quality/nsh-list-page-guard.py --mode enforce
gate python3 scripts/quality/nsh-list-page-guard.py --self-test
gate python3 scripts/quality/nsh-key-freshness-guard.py --mode enforce
gate python3 scripts/quality/nsh-key-freshness-guard.py --self-test
gate python3 scripts/quality/nsh-accessible-name-guard.py --mode enforce
gate python3 scripts/quality/nsh-accessible-name-guard.py --self-test
gate python3 scripts/quality/nsh-numeric-role-guard.py --mode enforce
gate python3 scripts/quality/nsh-numeric-role-guard.py --self-test
gate python3 scripts/quality/nsh-meta-string-guard.py --mode enforce
gate python3 scripts/quality/nsh-meta-string-guard.py --self-test
gate python3 scripts/quality/nsh-surface-ladder-guard.py --mode enforce
gate python3 scripts/quality/nsh-surface-ladder-guard.py --self-test
gate python3 scripts/quality/nsh-flag-shape-guard.py --mode enforce
gate python3 scripts/quality/nsh-flag-shape-guard.py --self-test
gate python3 scripts/quality/structure_gate_ownership.py --self-test
gate python3 scripts/quality/ci-dependencies-guard.py --self-test
gate python3 scripts/quality/ci-dependencies-guard.py --mode enforce
gate python3 scripts/parity/matrix_size.py
gate python3 scripts/parity/space_utilization.py --self-test
gate python3 scripts/parity/space_utilization.py --check-export
# Unversioned space legs audit historical batches only; they never establish 0.80 parity.
gate python3 scripts/parity/space_utilization.py --enforce
gate python3 scripts/parity/space_utilization.py --surface iced --enforce
gate python3 scripts/parity/space_utilization.py --surface bevy --enforce
# Missing current captures are pending, not a green verdict for either product.
gate python3 scripts/parity/space_utilization.py --surface nsh --current --enforce
gate python3 scripts/parity/space_utilization.py --surface slint --current --enforce
# The unified matrix is a committed artifact: this leg proves the generated
# rows are still there, in generated order, with the columns they own. Bevy
# joined this check when its matrix gained the shape column that names the
# contract page its frames are judged by.
gate python3 scripts/parity/generate_unified_matrix.py --check
gate python3 scripts/quality/slint-workbench-row-guard.py --mode enforce
gate python3 scripts/quality/slint-workbench-row-guard.py --self-test
gate python3 scripts/quality/slint-selector-segment-guard.py --mode enforce
gate python3 scripts/quality/slint-selector-segment-guard.py --self-test
gate python3 scripts/quality/slint-dashboard-grid-guard.py --mode enforce
gate python3 scripts/quality/slint-dashboard-grid-guard.py --self-test
gate python3 scripts/quality/slint-action-label-guard.py --mode enforce
gate python3 scripts/quality/slint-action-label-guard.py --self-test
gate python3 scripts/quality/slint-rail-edge-dialect-guard.py --mode enforce
gate python3 scripts/quality/slint-rail-edge-dialect-guard.py --self-test
gate python3 scripts/quality/slint-sidebar-separator-guard.py --mode enforce
gate python3 scripts/quality/slint-sidebar-separator-guard.py --self-test
gate python3 scripts/quality/slint-navigation-owner-guard.py --mode enforce
gate python3 scripts/quality/slint-navigation-owner-guard.py --self-test
gate python3 scripts/quality/page-name-guard.py --mode enforce
gate python3 scripts/quality/page-name-guard.py --self-test
gate python3 scripts/quality/slint-flag-shape-guard.py --mode enforce
gate python3 scripts/quality/slint-flag-shape-guard.py --self-test
gate python3 scripts/quality/flag-plate-guard.py --mode enforce
gate python3 scripts/quality/flag-plate-guard.py --self-test
gate python3 scripts/quality/structure-gate-guard.py --self-test
gate python3 scripts/quality/slint-theme-channel-guard.py --mode enforce
gate python3 scripts/quality/slint-theme-channel-guard.py --self-test
gate python3 scripts/quality/android-product-identity-guard.py
gate python3 scripts/quality/release-build-target-guard.py --self-test
gate python3 scripts/quality/release-build-target-guard.py
gate python3 scripts/quality/release-signing-material-guard.py --self-test
gate python3 scripts/quality/release-signing-material-guard.py --mode enforce
gate python3 scripts/quality/cargo-lock-sync-guard.py --self-test
gate python3 scripts/quality/cargo-lock-sync-guard.py
gate python3 scripts/release_signing_identity.py --self-test
gate python3 scripts/release_signing_identity.py --check
gate python3 scripts/quality/android-mihomo-assets-guard.py
gate python3 scripts/quality/apple-ci-deferral-guard.py
gate python3 scripts/quality/ci-trigger-guard.py
gate python3 scripts/quality/license-guard.py --self-test
gate python3 scripts/quality/license-guard.py --mode enforce
gate python3 scripts/quality/parity-coverage-guard.py --self-test
gate python3 scripts/quality/parity-coverage-guard.py --mode enforce
gate python3 scripts/quality/parity-reference-guard.py --self-test
gate python3 scripts/quality/parity-reference-guard.py --mode enforce
gate python3 scripts/quality/flclash-core-parity-guard.py --self-test
gate python3 scripts/quality/flclash-core-parity-guard.py --mode enforce
gate python3 scripts/quality/navigation-capability-owner-guard.py --mode enforce
gate python3 scripts/quality/navigation-capability-owner-guard.py --self-test
gate python3 scripts/quality/flclash-dashboard-widget-guard.py --self-test
gate python3 scripts/quality/flclash-dashboard-widget-guard.py --mode enforce
gate python3 scripts/quality/flclash-sidebar-expansion-guard.py --self-test
gate python3 scripts/quality/flclash-sidebar-expansion-guard.py --mode enforce
gate python3 scripts/quality/flclash-content-ground-guard.py --self-test
gate python3 scripts/quality/flclash-content-ground-guard.py --mode enforce
gate python3 scripts/quality/flclash-dashboard-ground-guard.py --self-test
gate python3 scripts/quality/flclash-dashboard-ground-guard.py --mode enforce
gate python3 scripts/quality/flclash-sidebar-void-guard.py --self-test
gate python3 scripts/quality/flclash-sidebar-void-guard.py --mode enforce
gate python3 scripts/quality/flclash-shell-reserve-guard.py --self-test
gate python3 scripts/quality/flclash-shell-reserve-guard.py --mode enforce
gate python3 scripts/quality/sidebar-expansion-owner-guard.py --self-test
gate python3 scripts/quality/sidebar-expansion-owner-guard.py --mode enforce
gate python3 scripts/quality/slint-relative-time-guard.py --self-test
gate python3 scripts/quality/slint-relative-time-guard.py --mode enforce
gate python3 scripts/quality/slint-profile-source-guard.py --self-test
gate python3 scripts/quality/slint-profile-source-guard.py --mode enforce
gate python3 scripts/quality/capability-reason-localization-guard.py --self-test
gate python3 scripts/quality/capability-reason-localization-guard.py
gate python3 scripts/quality/platform-evidence-guard.py --self-test
gate python3 scripts/quality/platform-evidence-guard.py --mode enforce
gate python3 scripts/platform/build-evidence-matrix.py --check
gate python3 scripts/quality/implicit-state-audit.py --self-test
gate python3 scripts/quality/implicit-state-audit.py --mode enforce
gate python3 scripts/quality/rule-target-owner-guard.py --self-test
gate python3 scripts/quality/rule-target-owner-guard.py --mode enforce
gate python3 -m unittest discover -s scripts/parity -p 'test_*.py'
# No current product-line package is a skip, including an archive-only checkout.
# Current packages still verify against their frames, the registry and their inputs.
gate python3 scripts/parity/evidence_package.py --self-test
gate python3 scripts/parity/evidence_package.py --verify .evidence/packages
gate python3 scripts/parity/resolve_surface_evidence.py --structure-only --report-json target/parity/structure.json

# ---------------------------------------------------------------------------
# Ecosystem and release pipeline gates (PUB-006.7, PUB-006.9, PUB-006.10,
# PUB-006.11). Every gate below is offline: the structure gate never
# compiles, never downloads and never starts a Core.
# ---------------------------------------------------------------------------
gate python3 scripts/quality/examples-guard.py --self-test
gate python3 scripts/quality/examples-guard.py --mode structure
gate python3 scripts/quality/sandbox-chaos-guard.py --self-test
gate python3 scripts/quality/sandbox-chaos-guard.py --mode structure
gate python3 scripts/quality/semver-compat-guard.py --self-test
gate python3 scripts/quality/semver-compat-guard.py --mode check
gate python3 scripts/quality/semver-compat-guard.py --mode negative
gate python3 scripts/quality/cross-build-guard.py --self-test
gate python3 scripts/quality/cross-build-guard.py --mode enforce
gate python3 scripts/quality/journey-rehearsal-guard.py --self-test
gate python3 scripts/quality/journey-rehearsal-guard.py --mode enforce

# ---------------------------------------------------------------------------
# Engineering constraint gates (dependency policy, toolchain pin, unsafe
# traceability, panic boundaries, library stdout, build scripts, feature
# matrix). Every gate below is offline: it reads TOML, sources and scripts, it
# never compiles, never downloads and never starts a Core.
# ---------------------------------------------------------------------------
gate python3 scripts/quality/dependency-policy-guard.py --self-test
gate python3 scripts/quality/dependency-policy-guard.py --mode enforce
gate python3 scripts/quality/dependency-freshness-guard.py --self-test
gate python3 scripts/quality/dependency-freshness-guard.py --mode enforce
gate python3 scripts/quality/public-registry-dependency-guard.py --self-test
gate python3 scripts/quality/public-registry-dependency-guard.py --mode enforce
gate python3 scripts/quality/toolchain-consistency-guard.py --self-test
gate python3 scripts/quality/toolchain-consistency-guard.py --mode enforce
gate python3 scripts/quality/lint-inheritance-guard.py --self-test
gate python3 scripts/quality/lint-inheritance-guard.py --mode enforce
gate python3 scripts/quality/unsafe-traceability-guard.py --self-test
gate python3 scripts/quality/unsafe-traceability-guard.py --mode enforce
gate python3 scripts/quality/panic-boundary-guard.py --self-test
gate python3 scripts/quality/panic-boundary-guard.py --mode enforce
gate python3 scripts/quality/stdout-discipline-guard.py --self-test
gate python3 scripts/quality/stdout-discipline-guard.py --mode enforce
gate python3 scripts/quality/build-surface-guard.py --self-test
gate python3 scripts/quality/build-surface-guard.py --mode enforce
gate python3 scripts/quality/feature-matrix-guard.py --self-test
gate python3 scripts/quality/feature-matrix-guard.py --mode enforce

# ---------------------------------------------------------------------------
# Summary: the whole batch reports once, and the ledger decides whether the
# failing set is the declared one.
# ---------------------------------------------------------------------------
# `executed` counts legs that really ran. A skipped leg is reported apart so it
# can never be mistaken for a standard this tree judged.
printf 'structure gate: %d leg(s) executed, %d failed, %d skipped\n' \
  "$((GATE_INDEX - SKIPPED_LEGS))" "$FAILED_LEGS" "$SKIPPED_LEGS" >&2
if [ "$FAILED_LEGS" -ne 0 ]; then
  cat "$GATE_FAILURES" >&2
fi
if [ "$SKIPPED_LEGS" -ne 0 ]; then
  cat "$GATE_SKIPS" >&2
fi
python3 scripts/quality/structure-gate-guard.py --mode enforce --failures "$GATE_FAILURES" --skips "$GATE_SKIPS" \
  || FAILED_LEGS=$((FAILED_LEGS + 1))
exit "$((FAILED_LEGS > 0 ? 1 : 0))"
