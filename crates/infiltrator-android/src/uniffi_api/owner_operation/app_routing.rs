//! App-routing revision fence and VPN activation lease.
//!
//! App-routing mutations advance their own revision and are blocked while a
//! tunnel activation lease is held. The typed state keeps the lease exclusive
//! without a boolean flag.

use super::AndroidVpnRoutingActivationLease;
use super::AndroidVpnRoutingActivationReleaseResult;
use super::AndroidVpnRoutingActivationResult;
use crate::ffi::{FfiErrorCode, FfiStatus};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync;

pub(in crate::uniffi_api) static APP_ROUTING_SERIALIZER: sync::Mutex<()> =
    sync::Mutex::const_new(());
static APP_ROUTING_REVISION: AtomicU64 = AtomicU64::new(1);
static NEXT_VPN_ROUTING_LEASE_ID: AtomicU64 = AtomicU64::new(1);
static VPN_ROUTING_ACTIVATION: Mutex<AppRoutingActivationState> =
    Mutex::new(AppRoutingActivationState::Available);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::uniffi_api) enum AppRoutingActivationState {
    Available,
    Active {
        lease: AndroidVpnRoutingActivationLease,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::uniffi_api) enum AppRoutingMutationPermission {
    Allowed,
    Blocked(FfiStatus),
}

impl AppRoutingActivationState {
    pub(in crate::uniffi_api) fn begin(
        &mut self,
        expected_routing_revision: u64,
        observed_routing_revision: u64,
        lease_id: u64,
    ) -> AndroidVpnRoutingActivationResult {
        match self {
            Self::Active { .. } => AndroidVpnRoutingActivationResult::Busy,
            Self::Available if expected_routing_revision != observed_routing_revision => {
                AndroidVpnRoutingActivationResult::Stale {
                    observed_routing_revision,
                }
            }
            Self::Available => {
                let lease = AndroidVpnRoutingActivationLease {
                    lease_id,
                    routing_revision: observed_routing_revision,
                };
                *self = Self::Active { lease };
                AndroidVpnRoutingActivationResult::Acquired { lease }
            }
        }
    }

    pub(in crate::uniffi_api) fn finish(
        &mut self,
        lease_id: u64,
    ) -> AndroidVpnRoutingActivationReleaseResult {
        match *self {
            Self::Available => AndroidVpnRoutingActivationReleaseResult::LeaseMissing,
            Self::Active { lease } if lease.lease_id != lease_id => {
                AndroidVpnRoutingActivationReleaseResult::LeaseMismatch
            }
            Self::Active { .. } => {
                *self = Self::Available;
                AndroidVpnRoutingActivationReleaseResult::Released
            }
        }
    }

    pub(in crate::uniffi_api) fn blocks_mutations(self) -> bool {
        matches!(self, Self::Active { .. })
    }
}

pub(in crate::uniffi_api) fn begin_vpn_routing_activation(
    expected_routing_revision: u64,
) -> AndroidVpnRoutingActivationResult {
    let Ok(mut state) = VPN_ROUTING_ACTIVATION.lock() else {
        return AndroidVpnRoutingActivationResult::Failed {
            status: FfiStatus::err(
                FfiErrorCode::Unknown,
                "VPN routing activation state is unavailable",
            ),
        };
    };
    if state.blocks_mutations() {
        return AndroidVpnRoutingActivationResult::Busy;
    }
    let observed_routing_revision = app_routing_revision();
    if expected_routing_revision != observed_routing_revision {
        return AndroidVpnRoutingActivationResult::Stale {
            observed_routing_revision,
        };
    }
    let lease_id =
        NEXT_VPN_ROUTING_LEASE_ID.try_update(Ordering::SeqCst, Ordering::SeqCst, |next| {
            next.checked_add(1)
        });
    let Ok(lease_id) = lease_id else {
        return AndroidVpnRoutingActivationResult::Failed {
            status: FfiStatus::err(
                FfiErrorCode::InvalidState,
                "VPN routing activation lease identifiers are exhausted",
            ),
        };
    };
    state.begin(
        expected_routing_revision,
        observed_routing_revision,
        lease_id,
    )
}

pub(in crate::uniffi_api) fn finish_vpn_routing_activation(
    lease_id: u64,
) -> AndroidVpnRoutingActivationReleaseResult {
    let Ok(mut state) = VPN_ROUTING_ACTIVATION.lock() else {
        return AndroidVpnRoutingActivationReleaseResult::Failed {
            status: FfiStatus::err(
                FfiErrorCode::Unknown,
                "VPN routing activation state is unavailable",
            ),
        };
    };
    state.finish(lease_id)
}

pub(in crate::uniffi_api) fn app_routing_mutation_permission() -> AppRoutingMutationPermission {
    match VPN_ROUTING_ACTIVATION.lock() {
        Ok(state) if !state.blocks_mutations() => AppRoutingMutationPermission::Allowed,
        Ok(_) => AppRoutingMutationPermission::Blocked(FfiStatus::err(
            FfiErrorCode::NotReady,
            "VPN routing cannot change while a tunnel activation lease is active",
        )),
        Err(_) => AppRoutingMutationPermission::Blocked(FfiStatus::err(
            FfiErrorCode::Unknown,
            "VPN routing activation state is unavailable; mutations are blocked",
        )),
    }
}

pub(in crate::uniffi_api) fn try_lock_app_routing() -> Result<sync::MutexGuard<'static, ()>, ()> {
    APP_ROUTING_SERIALIZER.try_lock().map_err(|_| ())
}

pub(in crate::uniffi_api) fn app_routing_revision() -> u64 {
    APP_ROUTING_REVISION.load(Ordering::SeqCst)
}

pub(in crate::uniffi_api) fn advance_app_routing_revision() -> Option<u64> {
    APP_ROUTING_REVISION
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |revision| {
            revision.checked_add(1)
        })
        .ok()
        .and_then(|revision| revision.checked_add(1))
}
