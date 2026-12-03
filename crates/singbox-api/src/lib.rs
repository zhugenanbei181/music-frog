//! Product composition surface for the sing-box backend.
//!
//! The engine itself (control API client, readiness probe, outbound/routing
//! adapters, process supervision, configuration codec and version probe) lives
//! in the neutral `singbox-driver` crate. This crate owns the product
//! capability declaration and product-scoped adapters which depend on product
//! ports, including the CoreScope- and revision-fenced Connections adapter.
pub mod capability_provider;
pub mod connection;
pub mod controller_endpoint;

use lurker_core_contract::identity::EngineId;

pub fn engine_id() -> EngineId {
    EngineId::sing_box()
}
