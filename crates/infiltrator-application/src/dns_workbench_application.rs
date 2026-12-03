//! DNS workbench read-model mapping shared by the surfaces.
//!
//! The domain profile is the single source of truth; these functions turn it
//! into the shared [`DnsPageSnapshot`] (Bevy projection and Iced render cache)
//! and into the shared workbench form draft. Iced's refresh path and the
//! surface reader both call the same mapping, so the two surfaces cannot show
//! different DNS facts.

use crate::dns_latency_application::DnsLatencyApplication;
use crate::dns_leak_application::{DnsLeakApplication, NO_ECHO_PORT_REASON};
use crate::stun_probe_application::StunProbeApplication;
use infiltrator_contract::dns::{
    DnsCoreSwitches, DnsEnhancedMode, DnsFakeIpFilterMode, DnsFallbackPolicy, DnsServerTag,
    DnsUpstreamProtocol, FakeIpMappingEntry, FakeIpMappingPool, FakeIpMappingSource,
    join_server_list,
};
use infiltrator_contract::dns_form::DnsWorkbenchForm;
use infiltrator_contract::dns_latency::DnsLatencyReport;
use infiltrator_contract::dns_leak::DnsLeakReport;
use infiltrator_contract::dns_self_heal::DnsSelfHealSnapshot;
use infiltrator_contract::profile_configuration::DnsConfiguration;
use infiltrator_contract::stun_probe::StunProbeReport;
use infiltrator_contract::surface_snapshot::{DnsPageSnapshot, DnsServerSnapshot};
use infiltrator_domain::dns_tester::DnsTester;
use infiltrator_domain::runtime::ConnectionSnapshot;

/// The protocol chip label for one configured nameserver address.
pub fn dns_protocol(address: &str) -> String {
    DnsUpstreamProtocol::from_address(address)
        .chip_label()
        .to_owned()
}

/// Project the configured upstream tiers into the shared server list.
///
/// Primary nameservers come first, then the fallback tier; each entry carries
/// its shared semantic tags and a `None` latency because the host exposes no
/// per-nameserver latency fact yet.
pub fn dns_servers(config: &DnsConfiguration) -> Vec<DnsServerSnapshot> {
    let primary = config.nameserver.clone().unwrap_or_default();
    let fallback = config.fallback.clone().unwrap_or_default();
    dns_servers_from_lists(primary, fallback)
}

/// Project explicit primary/fallback name lists (used by the runtime fallback
/// path where only the live config snapshot is available).
pub fn dns_servers_from_lists(
    primary: Vec<String>,
    fallback: Vec<String>,
) -> Vec<DnsServerSnapshot> {
    primary
        .into_iter()
        .map(|address| DnsServerSnapshot {
            protocol: dns_protocol(&address),
            tags: DnsServerTag::classify(&address, false),
            address,
            latency_ms: None,
            is_fallback: false,
        })
        .chain(fallback.into_iter().map(|address| DnsServerSnapshot {
            protocol: dns_protocol(&address),
            tags: DnsServerTag::classify(&address, true),
            address,
            latency_ms: None,
            is_fallback: true,
        }))
        .collect()
}

/// Build the shared DNS page read model from the configured profile.
pub fn dns_page_snapshot(config: &DnsConfiguration, fake_ip_range: String) -> DnsPageSnapshot {
    use infiltrator_contract::surface_snapshot::DnsPageSnapshot;
    DnsPageSnapshot {
        enhanced_mode: DnsEnhancedMode::from_config_value(config.enhanced_mode.as_deref()),
        cache_entries: 0,
        fake_ip_range,
        servers: dns_servers(config),
        switches: dns_core_switches(config),
        filter_mode: DnsFakeIpFilterMode::from_config_value(config.fake_ip_filter_mode.as_deref()),
        default_nameserver: config.default_nameserver.clone().unwrap_or_default(),
        fallback_policy: fallback_policy(config),
        fake_ip_filter: config.fake_ip_filter.clone().unwrap_or_default(),
        proxy_server_nameserver: config.proxy_server_nameserver.clone().unwrap_or_default(),
        direct_nameserver: config.direct_nameserver.clone().unwrap_or_default(),
        fake_ip_pool: FakeIpMappingPool::default(),
        latency: DnsLatencyReport::default(),
        stun: StunProbeReport::default(),
        self_heal: DnsSelfHealSnapshot::default(),
    }
}

/// DUAL-14-10: publish the last real probe into the shared page snapshot.
///
/// The report carries the honest per-server outcomes; each server row also
/// gets its measured round trip so the latency highlight renders the value the
/// host actually measured (and stays `None` when nothing was measured).
pub fn apply_latency_report(snapshot: &mut DnsPageSnapshot, report: &DnsLatencyReport) {
    snapshot.latency = report.clone();
    for server in &mut snapshot.servers {
        server.latency_ms = report.latency_of(&server.address);
    }
}

/// The honest last probe of this host (an empty typed refusal without one).
pub fn latency_report(application: Option<&DnsLatencyApplication>) -> DnsLatencyReport {
    application
        .map(DnsLatencyApplication::last_report)
        .unwrap_or_default()
}

/// DUAL-14-08: the honest last cross-source leak probe of this host (an empty
/// typed refusal without a configured echo source).
pub fn leak_report(application: Option<&DnsLeakApplication>) -> DnsLeakReport {
    application
        .map(DnsLeakApplication::last_report)
        .unwrap_or_else(|| DnsLeakReport::unsupported(NO_ECHO_PORT_REASON))
}

/// DUAL-14-09 (re-scoped): the honest last STUN UDP-egress probe of this host
/// (an empty typed refusal without a prober). The report is the host's own UDP
/// mapping, never a browser WebRTC result.
pub fn stun_report(application: Option<&StunProbeApplication>) -> StunProbeReport {
    application
        .map(StunProbeApplication::last_report)
        .unwrap_or_default()
}

/// DUAL-14-06: the Fake-IP bindings observed in the running core's live
/// connection table.
///
/// mihomo exposes no controller endpoint that lists its persisted Fake-IP
/// pool, but every connection it resolves in Fake-IP mode reports the original
/// `host` and the virtual `destinationIP`. Those two fields are a real
/// controller fact, so the workbench publishes exactly the bindings it can
/// observe and marks the source as `LiveConnections` — it never guesses the
/// rest of the pool.
pub fn fake_ip_pool_from_connections(
    range: &str,
    connections: Option<&ConnectionSnapshot>,
) -> FakeIpMappingPool {
    let Some(snapshot) = connections else {
        return FakeIpMappingPool::default();
    };
    let range = range.trim();
    if range.is_empty() {
        return FakeIpMappingPool {
            source: FakeIpMappingSource::Unsupported {
                reason: "fake-ip-range is not configured".to_owned(),
            },
            ..FakeIpMappingPool::default()
        };
    }

    let mut entries: Vec<FakeIpMappingEntry> = Vec::new();
    for connection in &snapshot.connections {
        let metadata = &connection.metadata;
        let host = metadata.host.trim();
        let address = metadata.destination_ip.trim();
        if host.is_empty() || address.is_empty() {
            continue;
        }
        if !DnsTester::check_fake_ip_range(address, range) {
            continue;
        }
        if entries.iter().any(|entry| entry.address == address) {
            continue;
        }
        entries.push(FakeIpMappingEntry {
            domain: host.to_owned(),
            address: address.to_owned(),
        });
    }
    entries.sort_by(|left, right| {
        left.domain
            .cmp(&right.domain)
            .then(left.address.cmp(&right.address))
    });
    FakeIpMappingPool {
        source: FakeIpMappingSource::LiveConnections,
        range: range.to_owned(),
        total: entries.len(),
        entries,
    }
}

/// Map the six profile switches onto the shared switch value object.
pub fn dns_core_switches(config: &DnsConfiguration) -> DnsCoreSwitches {
    DnsCoreSwitches {
        enable: config.enable.unwrap_or(false),
        ipv6: config.ipv6.unwrap_or(false),
        cache: config.cache.unwrap_or(false),
        use_hosts: config.use_hosts.unwrap_or(false),
        use_system_hosts: config.use_system_hosts.unwrap_or(false),
        respect_rules: config.respect_rules.unwrap_or(false),
    }
}

/// Map `fallback-filter` onto the shared fallback policy.
pub fn fallback_policy(config: &DnsConfiguration) -> DnsFallbackPolicy {
    let filter = config.fallback_filter.as_ref();
    DnsFallbackPolicy {
        geoip: filter.and_then(|filter| filter.geoip).unwrap_or(false),
        geoip_code: filter
            .and_then(|filter| filter.geoip_code.clone())
            .unwrap_or_default(),
        trigger_ipcidr: filter
            .and_then(|filter| filter.ipcidr.clone())
            .unwrap_or_default(),
    }
}

/// Seed the shared workbench form draft from the configured profile.
pub fn form_from_config(config: &DnsConfiguration) -> DnsWorkbenchForm {
    let snapshot = dns_page_snapshot(config, config.fake_ip_range.clone().unwrap_or_default());
    DnsWorkbenchForm::from_snapshot(&snapshot)
}

/// Canonical raw editor string for a list field, shared by both surfaces.
pub fn join_editor_list(entries: &[String]) -> String {
    join_server_list(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(test)]
    use crate::dns_latency_application::NO_PROBER_REASON;
    #[cfg(test)]
    use crate::dns_leak_application::NO_ECHO_PORT_REASON;
    use infiltrator_contract::dns::DnsFallbackPolicy;
    #[cfg(test)]
    use infiltrator_contract::dns_leak::DnsLeakConclusion;
    #[cfg(test)]
    use infiltrator_contract::profile_configuration::FallbackFilter;
    fn config() -> DnsConfiguration {
        DnsConfiguration {
            enable: Some(true),
            ipv6: Some(true),
            nameserver: Some(vec![
                "https://doh.pub/dns-query".to_owned(),
                "223.5.5.5".to_owned(),
            ]),
            fallback: Some(vec!["tls://1.0.0.1:853".to_owned()]),
            default_nameserver: Some(vec!["223.5.5.5".to_owned()]),
            proxy_server_nameserver: Some(vec!["tls://223.5.5.5:853".to_owned()]),
            direct_nameserver: Some(vec!["system".to_owned()]),
            fallback_filter: Some(FallbackFilter {
                geoip: Some(true),
                geoip_code: Some("CN".to_owned()),
                ipcidr: Some(vec!["192.168.0.0/16".to_owned()]),
                ..FallbackFilter::default()
            }),
            fake_ip_range: Some("198.18.0.1/16".to_owned()),
            fake_ip_filter: Some(vec!["*.lan".to_owned()]),
            ..DnsConfiguration::default()
        }
    }

    #[test]
    fn snapshot_exposes_every_workbench_tier_and_protocol_chip() {
        let snapshot = dns_page_snapshot(&config(), "198.18.0.1/16".to_owned());
        assert_eq!(snapshot.servers.len(), 3);
        assert_eq!(snapshot.servers[0].protocol, "DoH");
        assert_eq!(snapshot.servers[1].protocol, "UDP");
        assert_eq!(snapshot.servers[2].protocol, "DoT");
        assert!(snapshot.servers[2].is_fallback);
        assert_eq!(snapshot.default_nameserver, vec!["223.5.5.5".to_owned()]);
        assert_eq!(
            snapshot.proxy_server_nameserver,
            vec!["tls://223.5.5.5:853".to_owned()]
        );
        assert_eq!(snapshot.direct_nameserver, vec!["system".to_owned()]);
        assert_eq!(snapshot.fake_ip_filter, vec!["*.lan".to_owned()]);
        assert_eq!(
            snapshot.fallback_policy,
            DnsFallbackPolicy {
                geoip: true,
                geoip_code: "CN".to_owned(),
                trigger_ipcidr: vec!["192.168.0.0/16".to_owned()],
            }
        );
        assert!(snapshot.switches.enable);
        assert!(snapshot.switches.ipv6);
    }

    #[test]
    fn form_maps_both_directions_without_losing_a_field() {
        let form = form_from_config(&config());
        assert_eq!(form.nameserver, "https://doh.pub/dns-query, 223.5.5.5");
        assert_eq!(form.fallback, "tls://1.0.0.1:853");
        assert_eq!(form.bootstrap_nameserver, "223.5.5.5");
        assert_eq!(form.fake_ip_range, "198.18.0.1/16");
        assert_eq!(form.fallback_policy.trigger_ipcidr, "192.168.0.0/16");
        assert_eq!(
            form.patch().nameserver.as_deref().map(<[String]>::len),
            Some(2)
        );
        assert!(form.validate().is_empty());
        assert_eq!(join_editor_list(&["a".to_owned(), "b".to_owned()]), "a, b");
    }

    #[test]
    fn fake_ip_pool_publishes_only_observed_bindings() {
        use infiltrator_domain::runtime::{Connection, ConnectionMetadata, ConnectionSnapshot};

        let connection = |host: &str, destination: &str| Connection {
            id: format!("{host}-{destination}"),
            metadata: ConnectionMetadata {
                host: host.to_owned(),
                destination_ip: destination.to_owned(),
                dns_mode: "fake-ip".to_owned(),
                ..ConnectionMetadata::default()
            },
            ..Connection::default()
        };
        let snapshot = ConnectionSnapshot {
            connections: vec![
                connection("music.example.org", "198.18.0.5"),
                connection("cdn.example.net", "198.18.0.7"),
                // Outside the configured range: never published as a binding.
                connection("direct.example.com", "203.0.113.9"),
                // Duplicate address: one binding only.
                connection("dup.example.org", "198.18.0.5"),
                // Missing host: skipped rather than fabricated.
                connection("", "198.18.0.9"),
            ],
            ..ConnectionSnapshot::default()
        };

        let pool = fake_ip_pool_from_connections("198.18.0.1/16", Some(&snapshot));
        assert!(pool.is_observed_subset());
        assert_eq!(pool.range, "198.18.0.1/16");
        assert_eq!(pool.total, 2);
        assert_eq!(pool.entries[0].domain, "cdn.example.net");
        assert_eq!(pool.entries[1].address, "198.18.0.5");

        // A host without a connection feed stays honestly unsupported.
        let unsupported = fake_ip_pool_from_connections("198.18.0.1/16", None);
        assert!(!unsupported.is_observed_subset());
        assert_eq!(unsupported.total, 0);

        // Without a configured range there is nothing to filter against.
        let no_range = fake_ip_pool_from_connections("", Some(&snapshot));
        assert!(!no_range.is_observed_subset());
        assert!(no_range.entries.is_empty());
    }

    #[test]
    fn the_latency_report_fills_only_measured_server_rows() {
        use infiltrator_contract::dns_latency::{
            DEFAULT_PROBE_QUESTION, DnsLatencyReport, DnsProbeOutcome, DnsProbeTransport,
            DnsServerLatency,
        };

        let mut snapshot = dns_page_snapshot(&config(), "198.18.0.1/16".to_owned());
        assert!(
            snapshot
                .servers
                .iter()
                .all(|server| server.latency_ms.is_none())
        );
        assert!(!snapshot.latency.status.is_ready());

        let report = DnsLatencyReport::measured(
            DEFAULT_PROBE_QUESTION,
            vec![
                DnsServerLatency {
                    address: "https://doh.pub/dns-query".to_owned(),
                    is_fallback: false,
                    transport: DnsProbeTransport::Doh,
                    outcome: DnsProbeOutcome::Measured { rtt_ms: 23 },
                },
                DnsServerLatency {
                    address: "223.5.5.5".to_owned(),
                    is_fallback: false,
                    transport: DnsProbeTransport::Udp,
                    outcome: DnsProbeOutcome::TimedOut,
                },
                DnsServerLatency {
                    address: "tls://1.0.0.1:853".to_owned(),
                    is_fallback: true,
                    transport: DnsProbeTransport::Undrivable {
                        reason: "DoT is not probed by this host".to_owned(),
                    },
                    outcome: DnsProbeOutcome::NotProbed {
                        reason: "DoT is not probed by this host".to_owned(),
                    },
                },
            ],
        );
        apply_latency_report(&mut snapshot, &report);

        assert!(snapshot.latency.status.is_ready());
        assert_eq!(snapshot.servers[0].latency_ms, Some(23));
        assert_eq!(
            snapshot.servers[1].latency_ms, None,
            "a timeout stays empty"
        );
        assert_eq!(snapshot.servers[2].latency_ms, None);
        assert_eq!(latency_report(None).measured_count(), 0);
    }

    #[test]
    fn a_host_without_a_prober_keeps_the_typed_unsupported_status() {
        let application = DnsLatencyApplication::unconfigured();
        let report = latency_report(Some(&application));
        assert!(!report.status.is_ready());
        assert_eq!(report.status.reason(), Some(NO_PROBER_REASON));
        let mut snapshot = dns_page_snapshot(&config(), String::new());
        apply_latency_report(&mut snapshot, &report);
        assert!(!snapshot.latency.is_probed());
        assert!(snapshot.self_heal.checks.is_empty());
    }

    #[test]
    fn a_host_without_a_leak_fact_source_keeps_the_typed_unsupported_state() {
        let application = DnsLeakApplication::unconfigured();
        let report = leak_report(Some(&application));
        assert!(!report.status.is_ready());
        assert_eq!(report.status.reason(), Some(NO_ECHO_PORT_REASON));
        assert_eq!(
            report.conclusion(),
            DnsLeakConclusion::Unsupported {
                reason: NO_ECHO_PORT_REASON.to_owned()
            }
        );

        // A host with a prober but no controlled echo authority is just as
        // explicit, and the shared page snapshot never carries a verdict.
        let configured_but_sourceless = DnsLeakApplication::new(None, Vec::new());
        let report = leak_report(Some(&configured_but_sourceless));
        assert!(!report.conclusion().is_consistent());
        assert!(!report.conclusion().is_divergent());

        assert_eq!(
            leak_report(None),
            DnsLeakReport::unsupported(NO_ECHO_PORT_REASON)
        );
    }
}
