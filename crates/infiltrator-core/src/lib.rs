#![allow(
    clippy::too_many_arguments,
    clippy::never_loop,
    clippy::useless_conversion,
    clippy::needless_borrow,
    clippy::clone_on_copy,
    clippy::ptr_arg,
    clippy::collapsible_if
)]
pub mod app_routing_io;
pub mod apply;
pub mod apply_workspace;
pub mod backup_io;
pub mod backup_restore_port;
pub mod bench_harness;
pub mod bootstrap;
pub mod diagnostics_adapter;
pub mod dns_latency_io;
pub mod dns_leak_io;
pub mod dns_wire;
pub mod doctor;
pub mod doctor_port;
pub mod engine_version_backend_factory;
pub mod error;
pub mod factory_reset;
pub mod fake_ip_cache_io;
pub mod flow_control;
pub mod geo_io;
pub mod history;
pub mod host_io;
pub mod ip_quality_io;
pub mod mihomo_binary_selection;
pub mod profile_configuration_transaction;
pub mod profile_options_io;
pub mod profile_reset;
pub mod profile_store_io;
pub mod public_ip_io;
mod remote_profile_namespace;
pub mod settings_io;
pub mod settings_store;
pub mod smoke_e2e;
pub mod snapshot_io;
pub mod stun_io;
pub mod stun_wire;
pub mod subscription_io;
pub mod sync_port;
pub mod version_port;
