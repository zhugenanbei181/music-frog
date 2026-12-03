//! Typed outbound selection and URLTest/Fallback preferred-member writes.

use super::*;
use lurker_core_contract::outbound::inventory::{
    OutboundPreferredSelectionState, OutboundSelectionSet, SelectionAvailability,
};
use lurker_core_contract::outbound::probe::{OutboundSelectionIntent, OutboundSelectionRequest};

impl OutboundApplication {
    /// Apply a surface request against the exact inventory revision it
    /// observed. The application refreshes inventory before dispatch, so a
    /// stale request or an unsupported collection fails before the write port.
    pub async fn select_request(
        &self,
        scope: &CoreScope,
        request: &OutboundSelectionRequest,
    ) -> Result<OutboundInventorySnapshot, Failure> {
        request
            .validate_scope(scope)
            .map_err(|_| invalid_observation("outbound selection belongs to another engine"))?;
        let observed = self.inventory(scope.clone()).await?;
        if observed.revision() != request.expected_revision() {
            return Err(invalid_observation(
                "outbound selection request uses a stale snapshot revision",
            ));
        }
        validate_selection_target(&observed, request)?;
        if request.is_confirmed_by(&observed) {
            return Ok(observed);
        }

        let snapshot = match request.intent() {
            OutboundSelectionIntent::Select(outbound_id) => {
                self.port
                    .select(
                        scope.clone(),
                        request.expected_revision(),
                        request.collection_id().clone(),
                        outbound_id.clone(),
                    )
                    .await
            }
            OutboundSelectionIntent::PinPreferred(outbound_id) => {
                self.port
                    .pin_preferred(
                        scope.clone(),
                        request.expected_revision(),
                        request.collection_id().clone(),
                        outbound_id.clone(),
                    )
                    .await
            }
            OutboundSelectionIntent::ClearPreferred => {
                self.port
                    .clear_preferred(
                        scope.clone(),
                        request.expected_revision(),
                        request.collection_id().clone(),
                    )
                    .await
            }
        }
        .map_err(Failure::from)?;
        verify_scope(scope, snapshot.scope())?;
        verify_newer_revision(request.expected_revision(), snapshot.revision())?;
        if !request.is_confirmed_by(&snapshot) {
            return Err(invalid_observation(
                "outbound selection readback did not confirm the requested typed intent",
            ));
        }
        Ok(snapshot)
    }
}

fn validate_selection_target(
    snapshot: &OutboundInventorySnapshot,
    request: &OutboundSelectionRequest,
) -> Result<(), Failure> {
    let OutboundInventoryState::Ready { collections, .. } = snapshot.inventory() else {
        return Err(invalid_observation(
            "outbound inventory is not ready for selection",
        ));
    };
    let collection = collections
        .iter()
        .find(|collection| &collection.id == request.collection_id())
        .ok_or_else(|| {
            Failure::new(
                ErrorCode::InvalidInput,
                "outbound selection collection was not observed",
                false,
            )
        })?;
    match request.intent() {
        OutboundSelectionIntent::Select(outbound_id) => {
            if !collection.member_ids.contains(outbound_id) {
                return Err(not_a_member());
            }
            match collection.availability {
                SelectionAvailability::Selectable => Ok(()),
                SelectionAvailability::Unsupported => Err(Failure::unsupported(
                    "outbound selection is unsupported by the active backend",
                )),
                SelectionAvailability::Unknown => Err(Failure::new(
                    ErrorCode::NotReady,
                    "outbound selection availability has not been observed",
                    true,
                )),
                SelectionAvailability::ReadOnly | SelectionAvailability::Automatic => {
                    Err(Failure::new(
                        ErrorCode::InvalidState,
                        "observed outbound collection does not allow manual selection",
                        false,
                    ))
                }
            }
        }
        OutboundSelectionIntent::PinPreferred(outbound_id) => {
            if !collection.member_ids.contains(outbound_id) {
                return Err(not_a_member());
            }
            validate_preferred_capability(collection)
        }
        OutboundSelectionIntent::ClearPreferred => validate_preferred_capability(collection),
    }
}

fn validate_preferred_capability(collection: &OutboundSelectionSet) -> Result<(), Failure> {
    match &collection.preferred {
        OutboundPreferredSelectionState::Automatic
        | OutboundPreferredSelectionState::Pinned { .. } => Ok(()),
        OutboundPreferredSelectionState::Unsupported => Err(Failure::unsupported(
            "preferred-member writes are unsupported for this collection type",
        )),
        OutboundPreferredSelectionState::Unknown => Err(Failure::new(
            ErrorCode::NotReady,
            "preferred-member capability has not been observed",
            true,
        )),
    }
}

fn not_a_member() -> Failure {
    Failure::new(
        ErrorCode::InvalidInput,
        "outbound is not a member of the observed selection collection",
        false,
    )
}
