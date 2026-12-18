//! Desktop host capability declaration for the 0.30 application seam.

use infiltrator_contract::capability::{Availability, CapabilitySnapshot, CapabilityStatus};
use infiltrator_contract::surface::HostKind;
use infiltrator_ports::capability_provider::CapabilityProvider;
use lurker_core_contract::capability::Capability;

/// Static desktop capability set. Dynamic availability (for example a
/// missing privilege or an unavailable helper service) is reported by the
/// corresponding port operation, not hidden behind a false static claim.
#[derive(Clone, Copy, Debug, Default)]
pub struct DesktopHostCapabilities;

impl CapabilityProvider for DesktopHostCapabilities {
    fn host_kind(&self) -> HostKind {
        HostKind::Desktop
    }

    fn capabilities(&self) -> CapabilitySnapshot {
        let supported = |capability| CapabilityStatus {
            capability,
            availability: Availability::Supported,
        };
        CapabilitySnapshot::new(
            HostKind::Desktop,
            1,
            vec![
                supported(Capability::CoreLifecycle),
                supported(Capability::Profiles),
                supported(Capability::RoutingIntent),
                supported(Capability::Connections),
                supported(Capability::Logs),
                supported(Capability::Dns),
                supported(Capability::Tun),
                supported(Capability::SystemProxy),
                supported(Capability::LanAccessControl),
                supported(Capability::Ipv6Routing),
                CapabilityStatus {
                    capability: Capability::UwpLoopback,
                    availability: if cfg!(windows) {
                        Availability::Supported
                    } else {
                        Availability::Unsupported {
                            reason: "Windows CheckNetIsolation is unavailable on this host"
                                .to_owned(),
                        }
                    },
                },
                supported(Capability::PacService),
                supported(Capability::NetworkRoaming),
                CapabilityStatus {
                    capability: Capability::VpnService,
                    availability: Availability::Unsupported {
                        reason: "Android VpnService is a mobile-host capability".to_owned(),
                    },
                },
                supported(Capability::Autostart),
                supported(Capability::CoreVersionInstall),
                supported(Capability::WebDavSync),
                supported(Capability::AppRouting),
                // The desktop composes the public-egress probe, the IP
                // quality owner and the speedtest owner, so the host-only
                // commands of that family are authorized here instead of
                // being refused as an unregistered capability.
                supported(Capability::Speedtest),
            ],
        )
    }
}
