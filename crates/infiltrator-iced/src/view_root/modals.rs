//! Overlay modals and HUD dialogs for the view root.
//!
//! Each modal family lives in its own sibling module; this file only declares
//! them. The shared backdrop/card chrome is in [`card`].

pub(super) mod add_node;
pub(super) mod card;
pub(super) mod confirmation;
pub(super) mod dns_cache;
pub(super) mod dns_hosts;
// The capture probe reads this modal's scroll id to bind the frame's reveal
// target, so the module is reachable crate-wide and callers import the
// constant from here instead of re-exporting it (`import-guard`).
pub(crate) mod dns_query;
pub(crate) mod log_export;
pub(super) mod outbound_inspect;
pub(super) mod profile_share_qr;
pub(super) mod proxy_group_editor;
pub(super) mod proxy_group_order;
pub(super) mod proxy_probe_settings;
pub(super) mod rule_provider_diff;

pub(crate) mod rule_statistics;

pub(super) mod script_export;

pub(crate) mod snapshot_restore;
