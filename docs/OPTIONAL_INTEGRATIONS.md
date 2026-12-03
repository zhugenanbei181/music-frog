# Optional integrations outside the product scope

> 层级：L2

This document is the single decision record for third-party integrations that
are deliberately **not** part of a product release. "Not included" is a
complete answer only when it is typed and testable; it must not be a comment
that a later surface can silently contradict.

The machine-readable owner is
[`infiltrator_contract::optional_integration`](../crates/infiltrator-contract/src/optional_integration.rs):
`OptionalIntegration::{SubStore, Mcp}` each return
`OptionalIntegrationDecision::Unsupported { release, reason }`. A nextest pins
that every known integration is unsupported for `0.70` with a non-empty reason.

## Decision for 0.70

| Integration | State | Reason | What inclusion would require |
| --- | --- | --- | --- |
| Sub-Store | `Unsupported` | No typed subscription-source contract, owner port or credential model exists; the current subscription import path is a different owner and must not be reused as a shortcut | A typed remote-source intent, a scoped credential/secret owner, conflict and failure semantics, adapter evidence, and a capability entry — then UI entries may consume only that readback |
| MCP | `Unsupported` | MCP is an agent/tool server protocol, not a proxy-core capability; no typed tool/resource contract or owner exists | A typed tool/resource registry, explicit permission and lifetime model, host composition, and evidence for every exposed operation |

## Rules

- No UI surface may add a Sub-Store or MCP entry while this decision stands.
  A disabled control, a hidden menu row or a "coming soon" page is still a
  second product truth and is rejected by the shared typed-state rule.
- Adding an integration is a Core-first slice: contract → port → application →
  composition → UI. Changing the decision enum without those layers would only
  move the dishonesty.
- The decision is release-scoped. A later release that includes either
  integration must replace the `Unsupported` decision with a typed inclusion
  state and the evidence listed above; it may not leave both states alive.

## Verification

- `cargo nextest run -p infiltrator-contract` covers the decision and the
  stable wire names.
- `rg -i 'sub-?store|\bmcp\b' crates/ android/ --glob '!**/lumen-source/**'
  --glob '!**/optional_integration.rs'` must stay at zero production hits
  until the decision is replaced; the decision module itself is the one
  allowed place.
