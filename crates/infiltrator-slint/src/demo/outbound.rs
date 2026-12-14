//! The demo fixture's outbound inventory: the node/collection rows, their
//! per-node details and the UI preferences the proxies capture exercises.
//! Split out of `demo.rs` so the demo host keeps only window assembly.

use infiltrator_composition::capture_fixtures::outbound::proxy_fixture;
use infiltrator_composition::capture_fixtures::outbound_layout;
use lurker_core_contract::identity::{
    CoreGeneration, CoreIdentity, CoreInstanceId, CoreScope, EngineId,
};
use lurker_core_contract::outbound::details::OutboundDetailsSnapshot;
use lurker_core_contract::outbound::inventory::OutboundInventorySnapshot;
use lurker_core_contract::outbound::preferences::{OutboundLayout, OutboundUiPreferencesSnapshot};

pub(crate) fn demo_core_scope() -> CoreScope {
    CoreScope {
        identity: CoreIdentity {
            engine: EngineId::new("mihomo").expect("valid engine id"),
            instance: CoreInstanceId::new("demo-1").expect("valid instance id"),
            version: None,
        },
        generation: CoreGeneration::new(1),
        session_token: None,
    }
}

pub(crate) fn demo_outbound_inventory() -> (
    OutboundInventorySnapshot,
    OutboundDetailsSnapshot,
    OutboundUiPreferencesSnapshot,
) {
    proxy_fixture(
        demo_core_scope(),
        outbound_layout(OutboundLayout::CompactList),
    )
}
