//! Headless tests for the typed `RefreshIpQuality` owner command.

use crate::command_application::CommandApplication;
use crate::ip_quality_application::IpQualityApplication;
use async_trait::async_trait;
use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::command::CommandIntent;
use infiltrator_contract::ip_quality::{IpQualityRecord, IpRiskLevel, IpUsageType};
use infiltrator_contract::surface::HostKind;
use infiltrator_ports::capability_provider::CapabilityProvider;
use infiltrator_ports::ip_quality::IpQualityProbePort;
use lurker_core_contract::capability::Capability;
use lurker_core_ports::error::PortError;
use std::sync::{Arc, Mutex};

struct SupportedCapabilities;

impl CapabilityProvider for SupportedCapabilities {
    fn host_kind(&self) -> HostKind {
        HostKind::Desktop
    }

    fn capabilities(&self) -> CapabilitySnapshot {
        CapabilitySnapshot::new(
            HostKind::Desktop,
            1,
            vec![CapabilityStatus {
                capability: Capability::Speedtest,
                availability: Availability::Supported,
            }],
        )
    }
}

#[derive(Default)]
struct RecordingPort {
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl IpQualityProbePort for RecordingPort {
    async fn probe_ip_quality(&self, ip: &str) -> Result<IpQualityRecord, PortError> {
        self.calls.lock().expect("call lock").push(ip.to_owned());
        Ok(IpQualityRecord::new(
            ip,
            IpUsageType::Residential,
            IpRiskLevel::Clean,
            1_741_300_000_000,
        ))
    }

    async fn probe_active_ip_quality(&self) -> Result<IpQualityRecord, PortError> {
        self.calls
            .lock()
            .expect("call lock")
            .push("active".to_owned());
        Ok(IpQualityRecord::new(
            "203.0.113.7",
            IpUsageType::Residential,
            IpRiskLevel::Clean,
            1_741_300_000_000,
        ))
    }
}

#[tokio::test]
async fn an_explicit_refresh_probes_that_ip_and_fills_the_shared_cache() {
    let port = Arc::new(RecordingPort::default());
    let ip_quality = IpQualityApplication::new(Some(port.clone()));
    let commands = CommandApplication::new()
        .with_ip_quality(ip_quality.clone())
        .with_host_capabilities(Arc::new(SupportedCapabilities));

    commands
        .execute(CommandIntent::RefreshIpQuality {
            ip: Some("198.51.100.7".to_owned()),
        })
        .await
        .expect("the shared owner answers the probe");

    assert_eq!(
        *port.calls.lock().expect("call lock"),
        vec!["198.51.100.7".to_owned()]
    );
    let (record, _) = ip_quality
        .query_ip("198.51.100.7")
        .expect("the probe result is visible through the shared cache");
    assert_eq!(record.ip, "198.51.100.7");
}

#[tokio::test]
async fn a_refresh_without_an_ip_probes_the_active_egress() {
    let port = Arc::new(RecordingPort::default());
    let ip_quality = IpQualityApplication::new(Some(port.clone()));
    let commands = CommandApplication::new()
        .with_ip_quality(ip_quality.clone())
        .with_host_capabilities(Arc::new(SupportedCapabilities));

    commands
        .execute(CommandIntent::RefreshIpQuality { ip: None })
        .await
        .expect("the active-egress probe succeeds");

    assert_eq!(
        *port.calls.lock().expect("call lock"),
        vec!["active".to_owned()]
    );
    assert!(ip_quality.query_active().is_some());
}

#[tokio::test]
async fn a_refresh_without_a_composed_owner_is_unsupported() {
    let commands =
        CommandApplication::new().with_host_capabilities(Arc::new(SupportedCapabilities));

    let failure = commands
        .execute(CommandIntent::RefreshIpQuality { ip: None })
        .await
        .expect_err("no composed IP quality owner");

    assert!(failure.message.contains("IP quality"), "{failure:?}");
}
